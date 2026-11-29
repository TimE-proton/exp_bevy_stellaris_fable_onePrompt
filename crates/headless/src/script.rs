//! Das Drehbuch auf der Kommandozeile: Kriege, Friedensschlüsse, Bestellungen und
//! Flottenprogramme für `run`, `sweep`, `hash` und `fleets`. Gespielt wird es von
//! `sim::harness::WarScript`.

use clap::{Args, ValueEnum};
use sim::GameData;
use sim::ai::MilitaryMode;
use sim::battle::matchup::Side;
use sim::clock::DAYS_PER_YEAR;
use sim::harness::{ScriptedAct, ScriptedEvent, WarScript, YardChoice};
use sim::ids::PolityId;

#[derive(Args, Clone, Default)]
pub struct ScriptArgs {
    /// Krieg nach Drehbuch, beliebig oft: Zu Beginn des Jahres erklärt Gemeinschaft A
    /// (Nummer ab 0) der Gemeinschaft B den Krieg. Die Flotten führt die KI; ruht ihre
    /// militärische Führung (`--ai`), schickt das Drehbuch die Flotten von A im
    /// Blockadeauftrag in das Heimatsystem von B.
    #[arg(long, value_name = "JAHR:A:B", value_parser = parse_war)]
    pub war: Vec<ScriptedEvent>,
    /// Frieden nach Drehbuch, beliebig oft: Zu Beginn des Jahres schließt A mit B Frieden.
    #[arg(long, value_name = "JAHR:A:B", value_parser = parse_peace)]
    pub peace: Vec<ScriptedEvent>,
    /// Bestellung nach Drehbuch, beliebig oft: Zu Beginn des Jahres bestellt Gemeinschaft
    /// WER (Nummer ab 0, `alle` für jede) die Schiffe, z. B. `11:1:speer:1,dolch:2`. Mit
    /// `@kolonie` am Ende geht die Bestellung an die Kolonie mit den meisten Bauplätzen
    /// statt an die Hauptwelt.
    #[arg(long, value_name = "JAHR:WER:SCHIFFE[@ORT]")]
    pub order: Vec<String>,
    /// Flottenprogramm nach Drehbuch, beliebig oft: Vom Beginn des Jahres an hält WER
    /// (Nummer ab 0, `alle` für jede) seine Marine auf dem FAKTOR-fachen der Startflotte
    /// und bestellt jeden Monat nach, was fehlt, z. B. `10:alle:1` für Ersatz aller
    /// Verluste. Faktor 0 beendet das Programm.
    #[arg(long, value_name = "JAHR:WER:FAKTOR")]
    pub navy: Vec<String>,
    /// Fertiges Drehbuch. `grenzkrieg`: Gemeinschaft 0 erklärt zu Beginn des Jahres 25
    /// ihrem nächsten Nachbarn den Krieg und schließt zu Beginn des Jahres 45 Frieden.
    /// `grenzkrieg-angreifer-ruht` und `grenzkrieg-nachbar-ruht`: derselbe Krieg, aber
    /// die Flotten der einen Seite erhalten von der KI keine Befehle (sie rüstet weiter).
    /// `eroberung`: Gemeinschaft 0 hebt vom Jahr 20 an Truppen aus, erklärt zu Beginn des
    /// Jahres 25 ihrem nächsten Nachbarn den Krieg, belagert zuerst dessen nächste Welt
    /// und dann seinen Sitz und schließt zu Beginn des Jahres 45 Frieden, wenn er dann
    /// noch besteht; ihre Flotten führt dabei das Drehbuch.
    /// `feldzug`: Die Gemeinschaften 0 bis 3 erklären zu Beginn der Jahre 20, 25, 30 und
    /// 35 ihrem nächsten Nachbarn den Krieg und schließen je 15 Jahre später Frieden;
    /// Flotten, Belagerungen und Verteidigung führt auf allen Seiten die KI.
    /// `diplomat`: Gemeinschaft 0 führt vom ersten Tag an ein Spieler nach Drehbuch, der
    /// die Vereinigung sucht (Verträge, Beteiligungen, Vereinigung unter eigener Führung
    /// oder unter einem deutlich stärkeren Partner, Schutz für Kleine, nie Krieg); er hält
    /// seine Flotte vom Jahr 30 an zur Abschreckung auf dem Vierfachen der Startflotte und
    /// gibt im Krieg erst nach, wenn er deutlich zurückliegt. `eroberer`: Gemeinschaft 0
    /// führt ein Spieler nach Drehbuch, der vom Jahr 20 an schwache Nachbarn mit dem Ziel
    /// der Unterwerfung angreift, sich zwischen den Kriegen erholt und den Rücken mit Handel
    /// und Nichtangriff frei hält; er rüstet vom Jahr 15 an auf das Vierfache der
    /// Startflotte und hebt Truppen aus; seine Flotten führt vom Jahr 20 an das Drehbuch. `verweigerer`: Gemeinschaft 0 führt
    /// ein Spieler nach Drehbuch, der nie verhandelt (kein Vorschlag, keine Antwort).
    #[arg(long, value_enum)]
    pub preset: Option<Preset>,
    /// Militärische Führung durch die KI, beliebig oft: WER (Nummer ab 0, `alle` für
    /// jede) wird `aktiv` geführt (Vorgabe), mit `flotte-ruht` rüstet die Gemeinschaft,
    /// aber ihre Flotten erhalten keine Befehle, mit `ruht` ruht die militärische Führung
    /// ganz und ein Krieg nach Drehbuch schickt die Flotten selbst los.
    #[arg(long, value_name = "WER:ART")]
    pub ai: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Preset {
    Grenzkrieg,
    GrenzkriegAngreiferRuht,
    GrenzkriegNachbarRuht,
    Eroberung,
    Feldzug,
    Diplomat,
    Eroberer,
    Verweigerer,
}

impl ScriptArgs {
    /// Das Drehbuch aus allen Angaben. Entwürfe werden gegen die Spieldaten geprüft.
    pub fn script(&self, data: &GameData) -> Result<WarScript, String> {
        let mut events: Vec<ScriptedEvent> = self.war.iter().chain(&self.peace).cloned().collect();
        for text in &self.order {
            events
                .push(parse_order(data, text).map_err(|error| format!("--order {text}: {error}"))?);
        }
        for text in &self.navy {
            events.push(parse_navy(text).map_err(|error| format!("--navy {text}: {error}"))?);
        }
        for text in &self.ai {
            events.push(parse_mode(text).map_err(|error| format!("--ai {text}: {error}"))?);
        }
        if let Some(preset) = self.preset {
            match preset {
                Preset::Eroberung => events.extend(sim::harness::conquest_war()),
                Preset::Feldzug => events.extend(sim::harness::campaign_wars()),
                Preset::Diplomat => events.extend(sim::harness::diplomat_player()),
                Preset::Eroberer => events.extend(sim::harness::conqueror_player()),
                Preset::Verweigerer => events.extend(sim::harness::holdout_player()),
                _ => events.extend(sim::harness::border_war()),
            }
            let passive = MilitaryMode::PassiveFleet;
            match preset {
                Preset::Eroberung
                | Preset::Feldzug
                | Preset::Diplomat
                | Preset::Eroberer
                | Preset::Verweigerer => {}
                Preset::Grenzkrieg => {}
                Preset::GrenzkriegAngreiferRuht => events.push(ScriptedEvent {
                    day: 0,
                    act: ScriptedAct::Mode {
                        who: Some(PolityId(0)),
                        mode: passive,
                    },
                }),
                Preset::GrenzkriegNachbarRuht => events.push(ScriptedEvent {
                    day: 0,
                    act: ScriptedAct::NeighbourMode {
                        of: PolityId(0),
                        mode: passive,
                    },
                }),
            }
        }
        // Eine Nummer, die es zu Beginn nicht gibt, ist meist ein Tippfehler: Die Angabe
        // gilt dann erst, falls eine solche Gemeinschaft später entsteht.
        let starting = data.galaxy.polities;
        for event in &events {
            let (option, who) = match &event.act {
                ScriptedAct::Order { who, .. } => ("--order", *who),
                ScriptedAct::Navy { who, .. } => ("--navy", *who),
                ScriptedAct::Mode { who, .. } => ("--ai", *who),
                _ => continue,
            };
            if let Some(who) = who.filter(|who| who.0 >= starting) {
                eprintln!(
                    "Hinweis: {option} nennt Gemeinschaft {}; die Partie beginnt mit den Gemeinschaften 0 bis {}. Die Angabe wirkt nur, falls eine Gemeinschaft mit dieser Nummer später entsteht.",
                    who.0,
                    starting.saturating_sub(1)
                );
            }
        }
        Ok(WarScript::new(events))
    }
}

fn number(text: &str, what: &str) -> Result<u32, String> {
    text.trim()
        .parse::<u32>()
        .map_err(|_| format!("{what} „{}“ ist keine Zahl", text.trim()))
}

/// Liest `JAHR:A:B`, z. B. `12:0:3`, als Tag und die beiden Gemeinschaften.
fn parse_pair(text: &str) -> Result<(u64, PolityId, PolityId), String> {
    let parts: Vec<&str> = text.split(':').collect();
    let [year, a, b] = parts.as_slice() else {
        return Err("erwartet wird JAHR:A:B, z. B. 12:0:3".into());
    };
    let (a, b) = (
        PolityId(number(a, "Gemeinschaft")?),
        PolityId(number(b, "Gemeinschaft")?),
    );
    if a == b {
        return Err("A und B müssen verschiedene Gemeinschaften sein".into());
    }
    Ok((number(year, "Jahr")? as u64 * DAYS_PER_YEAR, a, b))
}

pub fn parse_war(text: &str) -> Result<ScriptedEvent, String> {
    parse_pair(text).map(|(day, a, b)| ScriptedEvent::war(day, a, b))
}

pub fn parse_peace(text: &str) -> Result<ScriptedEvent, String> {
    parse_pair(text).map(|(day, a, b)| ScriptedEvent::peace(day, a, b))
}

/// Liest `JAHR:WER:REST`: den Tag, die Gemeinschaft (`alle` oder `*` für jede) und den Rest.
fn parse_head(text: &str) -> Result<(u64, Option<PolityId>, &str), String> {
    let mut parts = text.splitn(3, ':');
    let (Some(year), Some(who), Some(rest)) = (parts.next(), parts.next(), parts.next()) else {
        return Err("erwartet wird JAHR:WER:…, z. B. 11:1:… oder 11:alle:…".into());
    };
    let who = match who.trim() {
        "alle" | "*" => None,
        other => Some(PolityId(number(other, "Gemeinschaft")?)),
    };
    Ok((number(year, "Jahr")? as u64 * DAYS_PER_YEAR, who, rest))
}

/// Liest `JAHR:WER:SCHIFFE[@ORT]`, z. B. `11:1:speer:1,dolch:2@kolonie`.
pub fn parse_order(data: &GameData, text: &str) -> Result<ScriptedEvent, String> {
    let (day, who, rest) = parse_head(text)?;
    let (ships, yard) = match rest.split_once('@') {
        None => (rest, YardChoice::Capital),
        Some((ships, place)) => (
            ships,
            match place.trim() {
                "hauptwelt" => YardChoice::Capital,
                "kolonie" => YardChoice::Colony,
                other => {
                    return Err(format!(
                        "unbekannter Ort „{other}“; möglich sind hauptwelt und kolonie"
                    ));
                }
            },
        ),
    };
    Ok(ScriptedEvent {
        day,
        act: ScriptedAct::Order {
            who,
            ships: Side::parse(data, ships)?.ships,
            yard,
        },
    })
}

/// Liest `JAHR:WER:FAKTOR`, z. B. `10:alle:2`.
pub fn parse_navy(text: &str) -> Result<ScriptedEvent, String> {
    let (day, who, rest) = parse_head(text)?;
    let factor: f32 = rest
        .trim()
        .parse()
        .map_err(|_| format!("Faktor „{}“ ist keine Zahl", rest.trim()))?;
    if !(0.0..=16.0).contains(&factor) {
        return Err("der Faktor muss zwischen 0 und 16 liegen".into());
    }
    Ok(ScriptedEvent {
        day,
        act: ScriptedAct::Navy { who, factor },
    })
}

/// Liest `WER:ART`, z. B. `alle:ruht` oder `1:flotte-ruht`. Gilt vom ersten Tag an.
pub fn parse_mode(text: &str) -> Result<ScriptedEvent, String> {
    let Some((who, mode)) = text.split_once(':') else {
        return Err("erwartet wird WER:ART, z. B. alle:ruht".into());
    };
    let who = match who.trim() {
        "alle" | "*" => None,
        other => Some(PolityId(number(other, "Gemeinschaft")?)),
    };
    let mode = match mode.trim() {
        "aktiv" => MilitaryMode::Active,
        "flotte-ruht" => MilitaryMode::PassiveFleet,
        "ruht" => MilitaryMode::Resting,
        other => {
            return Err(format!(
                "unbekannte Art „{other}“; möglich sind aktiv, flotte-ruht und ruht"
            ));
        }
    };
    Ok(ScriptedEvent {
        day: 0,
        act: ScriptedAct::Mode { who, mode },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_are_parsed_and_checked() {
        assert_eq!(
            parse_war("12:0:3"),
            Ok(ScriptedEvent::war(
                12 * DAYS_PER_YEAR,
                PolityId(0),
                PolityId(3)
            ))
        );
        assert_eq!(
            parse_peace(" 2 : 1 : 0 "),
            Ok(ScriptedEvent::peace(
                2 * DAYS_PER_YEAR,
                PolityId(1),
                PolityId(0)
            ))
        );
        assert!(parse_war("12:0").is_err());
        assert!(parse_war("zwölf:0:3").is_err());
        assert!(parse_war("12:2:2").is_err());
        let data = GameData::load_workspace().unwrap();
        assert!(ScriptArgs::default().script(&data).unwrap().is_empty());
        let args = ScriptArgs {
            war: vec![parse_war("1:0:1").unwrap()],
            ..Default::default()
        };
        assert!(!args.script(&data).unwrap().is_empty());
    }

    #[test]
    fn orders_and_programmes_are_parsed_against_the_game_data() {
        let data = GameData::load_workspace().unwrap();
        let speer = data.design_index("speer").unwrap();
        let dolch = data.design_index("dolch").unwrap();
        assert_eq!(
            parse_order(&data, "11:1:speer:1,dolch:2"),
            Ok(ScriptedEvent {
                day: 11 * DAYS_PER_YEAR,
                act: ScriptedAct::Order {
                    who: Some(PolityId(1)),
                    ships: vec![(speer, 1), (dolch, 2)],
                    yard: YardChoice::Capital,
                },
            })
        );
        assert_eq!(
            parse_order(&data, "3:alle:dolch@kolonie"),
            Ok(ScriptedEvent {
                day: 3 * DAYS_PER_YEAR,
                act: ScriptedAct::Order {
                    who: None,
                    ships: vec![(dolch, 1)],
                    yard: YardChoice::Colony,
                },
            })
        );
        assert!(parse_order(&data, "3:alle:kahn").is_err());
        assert!(parse_order(&data, "3:alle:dolch@mond").is_err());
        assert!(parse_order(&data, "dolch:2").is_err());
        assert_eq!(
            parse_navy("10:*:2.5"),
            Ok(ScriptedEvent {
                day: 10 * DAYS_PER_YEAR,
                act: ScriptedAct::Navy {
                    who: None,
                    factor: 2.5
                },
            })
        );
        assert_eq!(
            parse_mode("alle:ruht"),
            Ok(ScriptedEvent {
                day: 0,
                act: ScriptedAct::Mode {
                    who: None,
                    mode: MilitaryMode::Resting
                },
            })
        );
        assert!(parse_mode("1:schläft").is_err());
        assert!(parse_navy("10:0:viel").is_err());
        assert!(parse_navy("10:0:-1").is_err());
        // Fehler nennen die Angabe, an der es liegt.
        let args = ScriptArgs {
            order: vec!["3:alle:kahn".into()],
            ..Default::default()
        };
        assert!(
            args.script(&data)
                .unwrap_err()
                .starts_with("--order 3:alle:kahn: ")
        );
    }
}
