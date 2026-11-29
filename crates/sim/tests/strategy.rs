//! Die strategische Führung der KI: Kriegsziele, die zu Friedensbedingungen führen,
//! Grundhaltungen, die verschieden handeln, und das eine Ende jeder Partie.

use sim::GameData;
use sim::chronicle::{Chronicle, ChronicleKind};
use sim::clock::{DAYS_PER_MONTH, DAYS_PER_YEAR};
use sim::command::SimCommand;
use sim::diplomacy::occasion::{BIND, Occasion, Picture, STRIKE, SUBJUGATE, choice_probs};
use sim::diplomacy::{Archetype, Deal, Diplomacy, WarAim};
use sim::endgame::{Endgame, Path};
use sim::harness::{Headless, WarScript, holdout_player, nearest_neighbour, run_tracked};
use sim::ids::PolityId;
use sim::state::{SimConfig, money_drift};
use std::sync::OnceLock;

/// Spieldaten ohne Gründerzeit: Die KI führt ihre Beziehungen vom ersten Tag an.
fn data() -> &'static GameData {
    static DATA: OnceLock<GameData> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut data = GameData::load_workspace().unwrap();
        data.diplomacy.levers.founding_years = 0;
        data
    })
}

fn diplomacy(sim: &Headless) -> &Diplomacy {
    sim.world().resource::<Diplomacy>()
}

fn end_entries(sim: &Headless) -> usize {
    sim.world()
        .resource::<Chronicle>()
        .entries
        .iter()
        .filter(|entry| entry.kind == ChronicleKind::End)
        .count()
}

/// Eine Lage, in der beide gleich stark sind und keiner mehr wachsen kann.
fn crowded() -> Picture {
    Picture {
        ratio: 0.3,
        share_me: 0.2,
        share_other: 0.15,
        own_fleet: 200.0,
        other_fleet: (90.0, 130.0),
        hops: 3.0,
        dep: 0.05,
        aff: 0.8,
        trust: 0.6,
        tension: 30.0,
        want: 1.0,
        ..Picture::default()
    }
}

#[test]
fn the_archetypes_choose_differently_in_the_same_situation() {
    let data = data();
    let levers = &data.diplomacy.levers;
    let profile = |archetype: Archetype| &data.diplomacy.archetypes[archetype.index()];
    let opening = |archetype: Archetype| {
        choice_probs(profile(archetype), &Occasion::Opening(crowded()), levers)
    };
    let aim = |archetype: Archetype| {
        choice_probs(profile(archetype), &Occasion::Aim(crowded()), levers)[SUBJUGATE]
    };
    let expansionist = opening(Archetype::Expansionist);
    let cooperative = opening(Archetype::Cooperative);
    // Die Expansionistische schlägt eher zu, die Kooperative bindet eher.
    assert!(
        expansionist[STRIKE] > cooperative[STRIKE] + 0.3,
        "{expansionist:?} {cooperative:?}"
    );
    assert!(
        cooperative[BIND] > expansionist[BIND] + 0.3,
        "{expansionist:?} {cooperative:?}"
    );
    // Wer zuschlägt, will unterwerfen, wenn er gierig ist, sonst begrenzt bleiben.
    assert!(aim(Archetype::Expansionist) > 0.9);
    assert!(aim(Archetype::Cooperative) < 0.5);
    // Eine vertragstreue Gemeinschaft schlägt gegen Partner kaum zu.
    let bound = Picture {
        rungs: 4.0,
        ..crowded()
    };
    let against_partner = choice_probs(
        profile(Archetype::Cooperative),
        &Occasion::Opening(bound),
        levers,
    );
    assert!(against_partner[STRIKE] < 0.05, "{against_partner:?}");
}

/// Gibt der Seite `victor` im Krieg gegen `loser` einen Vorsprung, als hätte sie dem
/// Gegner einen Teil seiner Bevölkerung genommen.
fn lead(sim: &mut Headless, victor: PolityId, loser: PolityId, share: f64) {
    let mut diplomacy = sim.world_mut().resource_mut::<Diplomacy>();
    let war = diplomacy.relation_mut(victor, loser).war.as_mut().unwrap();
    let (us, them) = (
        sim::diplomacy::relations::side(victor, loser),
        sim::diplomacy::relations::side(loser, victor),
    );
    war.taken[us] = share * war.pop0[them];
}

#[test]
fn an_ai_war_aim_leads_to_its_peace_terms() {
    let mut sim = Headless::new(
        data().clone(),
        SimConfig {
            seed: 8,
            player: None,
        },
    );
    sim.run_days(2 * DAYS_PER_YEAR);
    let a = PolityId(0);
    let b = nearest_neighbour(sim.galaxy(), sim.polities(), a).unwrap();
    sim.issue(
        a,
        SimCommand::DeclareWarWithAim {
            target: b,
            aim: WarAim::Subjugation,
        },
    );
    sim.run_days(1);
    assert!(diplomacy(&sim).at_war(a, b));
    // Nach einigen Monaten liegt der Angreifer weit vorn: Er fordert, was sein Ziel ist.
    sim.run_days(7 * DAYS_PER_MONTH);
    if diplomacy(&sim).at_war(a, b) {
        lead(&mut sim, a, b, 0.4);
    }
    let mut demanded = false;
    for _ in 0..(3 * DAYS_PER_MONTH) {
        sim.run_days(1);
        let diplomacy = diplomacy(&sim);
        demanded |= diplomacy.proposals.iter().any(|proposal| {
            proposal.from == a && matches!(&proposal.deal, Deal::Peace(terms) if terms.subjugate)
        }) || diplomacy.history.iter().any(|record| {
            record.proposal.from == a
                && matches!(&record.proposal.deal, Deal::Peace(terms) if terms.subjugate)
        });
        if demanded {
            break;
        }
    }
    assert!(demanded, "der Sieger fordert die Unterwerfung");
    // Der Unterlegene nimmt an oder lehnt ab; nimmt er an, ist er Schützling.
    sim.run_days(DAYS_PER_MONTH);
    let diplomacy = diplomacy(&sim);
    if !diplomacy.at_war(a, b) {
        assert_eq!(diplomacy.overlord_of(b), Some(a));
        assert_eq!(diplomacy.tally.subjugations, 1);
    }
    assert_eq!(money_drift(sim.world()), Some(0));
}

#[test]
fn a_community_reduced_to_its_seat_ends_the_game_once_and_the_clock_stops() {
    // Klein gerechnet: Alle außer zwei gehen früh in einer auf, die zweite verliert
    // ihre Welten bis auf die Hauptwelt und fällt unter die Schwelle der Souveränität.
    let mut sim = Headless::new(
        data().clone(),
        SimConfig {
            seed: 5,
            player: None,
        },
    );
    sim.run_days(DAYS_PER_YEAR);
    let tick = sim.clock().tick;
    let ids: Vec<PolityId> = sim.polities().alive().map(|polity| polity.id).collect();
    let (lead_id, last) = (ids[0], ids[1]);
    for other in &ids[2..] {
        sim.succession(|s| s.absorb(*other, lead_id, Path::Joined, tick))
            .unwrap();
    }
    // Die Zweite unterstellt sich gewollt: Es bleibt ein Verbund.
    sim.succession(|s| s.subordinate(last, lead_id, true, tick))
        .unwrap();
    sim.run_days(2 * DAYS_PER_MONTH);
    let outcome = sim.outcome().expect("die Partie ist zu Ende");
    assert_eq!(outcome.survivor, Some(lead_id));
    assert_eq!(end_entries(&sim), 1);
    let (day, hash) = (sim.clock().day(), sim.hash());
    sim.run_days(5 * DAYS_PER_YEAR);
    assert_eq!(sim.clock().day(), day, "nach dem Ende steht die Uhr");
    assert_eq!(sim.hash(), hash);
    assert_eq!(end_entries(&sim), 1);
    // Der Ausgang steht im Spielstand und übersteht das Laden.
    let save = sim.save();
    let loaded = Headless::from_save(data().clone(), save);
    assert_eq!(loaded.outcome(), Some(outcome));
    assert_eq!(loaded.world().resource::<Endgame>().outcome, Some(outcome));
}

/// Lange Läufe (Prüfung 13 der Synthese): Jede Partie endet genau einmal, innerhalb von
/// 250 Jahren, und gleich gerechnet gleich; ohne Drehbuch, mit einem Spieler nach
/// Drehbuch, der nie verhandelt (Verweigerer), und mit einem, der die Vereinigung sucht.
/// Dauert in der Prüfung ohne Optimierung lange.
#[test]
#[ignore]
fn every_game_ends_once_within_250_years() {
    use sim::harness::diplomat_player;
    let data = GameData::load_workspace().unwrap();
    let scripts = [
        ("ohne Drehbuch", WarScript::default()),
        ("Verweigerer", WarScript::new(holdout_player())),
        ("Diplomat", WarScript::new(diplomat_player())),
    ];
    for (name, script) in &scripts {
        for seed in 0..4 {
            let (sim, violation, _) = run_tracked(&data, seed, 250 * DAYS_PER_YEAR, script);
            assert_eq!(violation, None, "{name}, Seed {seed}");
            assert!(sim.outcome().is_some(), "{name}, Seed {seed} endet nicht");
            assert_eq!(end_entries(&sim), 1, "{name}, Seed {seed}");
            let (again, _, _) = run_tracked(&data, seed, 250 * DAYS_PER_YEAR, script);
            assert_eq!(again.hash(), sim.hash(), "{name}, Seed {seed}");
        }
    }
}

/// Über viele Partien gemessen: Die wahre Grundhaltung prägt, was eine Gemeinschaft tut.
/// Expansionistische erklären mehr Kriege, unterwerfen mehr und verhängen mehr Embargos
/// als kooperative, und sie brechen nicht seltener Verträge. Braucht das Merkmal `reveal` (in
/// `cargo test --workspace` durch `crates/headless` eingeschaltet) und dauert lange.
#[cfg(feature = "reveal")]
#[test]
#[ignore]
fn the_true_archetype_shows_in_what_a_community_does() {
    use sim::harness::summarize;
    let data = GameData::load_workspace().unwrap();
    // Je Grundhaltung: Gemeinschaften, Kriege, Unterwerfungen, Embargos, Brüche.
    let mut sums = [[0u32; 5]; 4];
    for seed in 0..8 {
        let (sim, violation, _) =
            run_tracked(&data, seed, 120 * DAYS_PER_YEAR, &WarScript::default());
        assert_eq!(violation, None, "Seed {seed}");
        let summary = summarize(&sim);
        for (index, archetype) in summary.archetypes.iter().enumerate() {
            let Some(archetype) = archetype else { continue };
            let Some(acts) = summary.diplomacy.by_polity.get(index) else {
                continue;
            };
            let sum = &mut sums[archetype.index()];
            sum[0] += 1;
            sum[1] += acts.wars;
            sum[2] += acts.subjugated;
            sum[3] += acts.embargoes;
            sum[4] += acts.breaches;
        }
    }
    let per = |archetype: Archetype, column: usize| {
        let sum = sums[archetype.index()];
        sum[column] as f64 / sum[0].max(1) as f64
    };
    let (coop, exp) = (Archetype::Cooperative, Archetype::Expansionist);
    assert!(per(exp, 1) > 2.0 * per(coop, 1), "Kriege {sums:?}");
    assert!(per(exp, 2) > per(coop, 2), "Unterwerfungen {sums:?}");
    assert!(per(exp, 3) > per(coop, 3), "Embargos {sums:?}");
    assert!(per(coop, 4) <= per(exp, 4), "Brüche {sums:?}");
}

/// Prüfung 11 der Synthese: Mit reinen Haltungen ohne Drift erkennt das Verhalten die
/// Grundhaltung. Über acht Partien führt in den Jahren 60, 75 und 90 die wahre
/// Grundhaltung in wenigstens 60 % der fremden Dossiers über freie Gemeinschaften. Braucht
/// das Merkmal `reveal` und dauert lange.
#[cfg(feature = "reveal")]
#[test]
#[ignore]
fn behaviour_identifies_archetype() {
    let mut data = GameData::load_workspace().unwrap();
    let levers = &mut data.diplomacy.levers;
    levers.drift = 0.0;
    levers.anchor_main = 1.0;
    levers.anchor_rest = 0.0;
    let seeds: u64 = std::env::var("KONFLUENZ_SEEDS")
        .ok()
        .and_then(|text| text.parse().ok())
        .unwrap_or(8);
    let mut confusion = [[0u32; 4]; 4];
    for seed in 0..seeds {
        let (_, violation, marks) =
            run_tracked(&data, seed, 91 * DAYS_PER_YEAR, &WarScript::default());
        assert_eq!(violation, None, "Seed {seed}");
        for mark in marks
            .iter()
            .filter(|mark| [60, 75, 90].contains(&mark.year))
        {
            for (row, add) in confusion.iter_mut().zip(mark.confusion) {
                for (slot, value) in row.iter_mut().zip(add) {
                    *slot += value;
                }
            }
        }
    }
    let judged: u32 = confusion.iter().flatten().sum();
    let hits: u32 = (0..4).map(|index| confusion[index][index]).sum();
    let share = hits as f64 / judged.max(1) as f64;
    println!("Treffer {share:.2} von {judged}: {confusion:?}");
    assert!(judged >= 100, "zu wenige Dossiers: {judged}");
    assert!(share >= 0.6, "Treffer {share:.2}: {confusion:?}");
}

/// Zwei Gemeinschaften, die nebeneinander bestehen, ohne dass eine nachgibt: Im Endkampf
/// schlägt die KI zu, und der Krieg endet mit der Unterwerfung dessen, der deutlich
/// zurückliegt, oder ohne Sieger damit, dass der Schwächere sich dem Stärkeren unterstellt.
/// Das gilt auch, wenn die andere Seite nie verhandelt (ein Verweigerer nach Drehbuch).
/// Klein gerechnet: zwei Gemeinschaften, kurze Fristen.
#[test]
fn a_stalemate_of_two_ends_in_the_last_stand() {
    let mut small = data().clone();
    small.galaxy.polities = 2;
    let levers = &mut small.diplomacy.levers;
    levers.endgame_still_years = 3;
    levers.war_max_months = 24;
    levers.prep_days = 30;
    for script in [WarScript::default(), WarScript::new(holdout_player())] {
        let holdout = !script.is_empty();
        let (sim, violation, _) = run_tracked(&small, 2, 40 * DAYS_PER_YEAR, &script);
        assert_eq!(violation, None, "Verweigerer: {holdout}");
        let outcome = sim
            .outcome()
            .unwrap_or_else(|| panic!("die Partie endet (Verweigerer: {holdout})"));
        assert!(outcome.survivor.is_some());
        assert_eq!(end_entries(&sim), 1);
        assert_eq!(money_drift(sim.world()), Some(0));
        if holdout {
            // Der Verweigerer hat nichts beantwortet: Er wurde unterworfen, er hat die KI
            // im Endkampf unterworfen, oder der Endkampf endete ohne Sieger, und der
            // Schwächere stellte sich unter den Stärkeren.
            let diplomacy = diplomacy(&sim);
            assert!(
                diplomacy.tally.subjugations >= 1
                    || sim
                        .polities()
                        .list
                        .iter()
                        .any(|polity| diplomacy.overlord_of(polity.id).is_some())
            );
        }
    }
}

/// Spielstand mitten in der Partie, nach der Gründerzeit: laufende Pläne der KI, ein Krieg
/// des Drehbuchs und eine Gemeinschaft, deren Diplomatie ein Drehbuch führt, überstehen
/// Speichern und Laden, und die Partie läuft danach bitgleich weiter.
#[cfg(feature = "reveal")]
#[test]
fn strategy_survives_save_and_load_bit_for_bit() {
    use sim::ai::AiState;
    use sim::harness::{ScriptedAct, ScriptedEvent};
    use sim::state::SaveGame;
    let data = GameData::load_workspace().unwrap();
    let year = DAYS_PER_YEAR;
    let mut sim = Headless::new(
        data.clone(),
        SimConfig {
            seed: 7,
            player: None,
        },
    );
    let a = PolityId(0);
    let script = WarScript::new(vec![
        ScriptedEvent {
            day: 0,
            act: ScriptedAct::Player {
                who: PolityId(2),
                style: sim::harness::PlayerStyle::Holdout,
            },
        },
        ScriptedEvent {
            day: 41 * year,
            act: ScriptedAct::BorderWar { a },
        },
    ]);
    script.run_until(&mut sim, 43 * year, false);
    let ai = sim.world().resource::<AiState>();
    assert!(ai.minds.plan_count() > 0, "die KI hat Pläne");
    assert!(
        !ai.scripted_wars.is_empty(),
        "ein Krieg des Drehbuchs läuft"
    );
    assert!(!ai.diplomacy_hold.is_empty());
    let text = sim.save().to_ron().unwrap();
    let mut loaded = Headless::from_save(data.clone(), SaveGame::from_ron(&text).unwrap());
    assert_eq!(loaded.hash(), sim.hash());
    assert_eq!(
        loaded.world().resource::<AiState>(),
        sim.world().resource::<AiState>()
    );
    sim.run_days(400);
    loaded.run_days(400);
    assert_eq!(loaded.hash(), sim.hash());
    assert_eq!(money_drift(loaded.world()), Some(0));
}
