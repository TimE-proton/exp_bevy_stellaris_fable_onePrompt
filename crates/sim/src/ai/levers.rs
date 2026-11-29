//! Die Hebel der KI: die einzige Stelle, an der sie Flotten-, Werft-, Forschungs- und
//! Belagerungsbefehle erteilt.
//!
//! Jeder Hebel vergleicht den gewünschten mit dem bestehenden Zustand und stellt nur dann
//! einen Befehl ein, wenn sich etwas ändern soll und der Befehl nach den Regeln angenommen
//! würde. Er gibt zurück, ob er einen Befehl erteilt hat. Die Belagerung
//! ([`super::siege`]) steuert über dieselben Hebel; spätere Planer (Kriegsziele,
//! Diplomatie) tun es ebenso, statt eigene Befehle zu erteilen.

use crate::battle::{Doctrine, Formation};
use crate::command::{CommandQueue, CommandSource, SimCommand};
use crate::data::{GameData, ShipClass};
use crate::diplomacy::Diplomacy;
use crate::economy::Economy;
use crate::fleet::{Battles, BuildOrder, Fleet, Fleets, Stance, supply_base, yard_slots};
use crate::galaxy::Galaxy;
use crate::ids::{PlanetId, PolityId, ShipId, SystemId};
use crate::polity::Polities;
use crate::siege::{DefensePlan, PlanetDefense, Posture, SiegeOrders, Sieges};
use crate::tech::PolityResearch;

/// Die Hand einer Gemeinschaft an den Hebeln: Sie erteilt Befehle in deren Namen.
pub struct Hand<'a> {
    queue: &'a mut CommandQueue,
    polity: PolityId,
    /// Karte für Marschbefehle bei geschlossenen Grenzen ([`Hand::with_map`]).
    map: Option<Map<'a>>,
}

/// Was die Hand braucht, um einen Marschbefehl so zu prüfen wie der Kern: Galaxie,
/// Diplomatie und je System, ob die Flotten der Gemeinschaft es betreten dürfen.
struct Map<'a> {
    galaxy: &'a Galaxy,
    diplomacy: &'a Diplomacy,
    open: Vec<bool>,
}

impl Map<'_> {
    /// Nähme der Kern den Marschbefehl an ([`crate::command`], `MoveFleet`)? Das Ziel muss
    /// betretbar sein, und ein Weg dorthin darf nur offenes Gebiet berühren; wer in einem
    /// System steht, das ihm nicht mehr offensteht, darf durch das Gebiet desselben
    /// Besitzers hinaus.
    fn admits(&self, fleet: &Fleet, to: SystemId) -> bool {
        let galaxy = self.galaxy;
        let (Some(_), Some(open_here)) = (
            galaxy.systems.get(to.index()),
            self.open.get(fleet.system.index()).copied(),
        ) else {
            return false;
        };
        let leaving = !open_here;
        let here_owner = galaxy.system_owner(fleet.system);
        if let Some(owner) = galaxy.system_owner(to)
            && !self.diplomacy.may_enter(fleet.owner, Some(owner))
            && !(leaving && Some(owner) == here_owner && to == fleet.system)
        {
            return false;
        }
        let passable = |system: SystemId| {
            self.open[system.index()]
                || (leaving && here_owner.is_some() && galaxy.system_owner(system) == here_owner)
        };
        let from = if fleet.is_docked() {
            fleet.system
        } else {
            fleet.route[0]
        };
        from == to || galaxy.shortest_path(from, to, passable).is_some()
    }
}

/// Ziel eines Marschbefehls, den eine Flotte gerade ausführt; sonst das System, in dem
/// sie liegt.
pub fn destination(fleet: &Fleet) -> SystemId {
    fleet.route.last().copied().unwrap_or(fleet.system)
}

/// Marschziel auf dem Weg von `from` nach `to`, das die Systeme meidet, für die `avoid`
/// gilt (außer `to` selbst): das fernste System des kürzesten Wegs durch offenes Gebiet
/// (`open`), der sie umgeht, zu dem auch ein Marschbefehl genau diesen Weg nähme. Führt
/// kein solcher Weg zum Ziel, gilt `to`.
pub fn waypoint(
    galaxy: &Galaxy,
    open: &[bool],
    from: SystemId,
    to: SystemId,
    avoid: impl Fn(SystemId) -> bool,
) -> SystemId {
    let passable = |system: SystemId| open.get(system.index()).copied().unwrap_or(false);
    let Some(safe) = galaxy.shortest_path(from, to, |system| passable(system) && !avoid(system))
    else {
        return to;
    };
    for end in (1..safe.len()).rev() {
        let step = safe[end];
        if galaxy
            .shortest_path(from, step, passable)
            .is_some_and(|path| path[..] == safe[..=end])
        {
            return step;
        }
    }
    to
}

/// Hat die Gemeinschaft in diesem System eine Werft (für Instandsetzung und Stilllegung)?
pub fn has_yard(
    data: &GameData,
    galaxy: &Galaxy,
    economy: &Economy,
    polities: &Polities,
    fleets: &Fleets,
    polity: PolityId,
    system: SystemId,
) -> bool {
    galaxy.planets_in(system).any(|planet| {
        planet.owner == Some(polity)
            && yard_slots(data, galaxy, economy, polities, fleets, planet.id) > 0
    })
}

/// Eigene Werften, die heute einen freien Bauplatz haben und arbeiten können: im eigenen
/// Gebiet ([`supply_base`]), nicht blockiert, ohne feindliche Flotte im System. Je Welt
/// die Zahl der freien Plätze, aufsteigend nach Welt.
pub fn free_yards(
    data: &GameData,
    galaxy: &Galaxy,
    economy: &Economy,
    polities: &Polities,
    fleets: &Fleets,
    diplomacy: &Diplomacy,
    polity: PolityId,
) -> Vec<(PlanetId, u32)> {
    let limit = data.balance.military.yard_queue;
    galaxy
        .planets_of(polity)
        .filter(|planet| {
            supply_base(galaxy, diplomacy, polity, planet.system)
                && !fleets.is_blockaded(planet.system)
                && !fleets
                    .docked_in(planet.system)
                    .any(|fleet| diplomacy.at_war(fleet.owner, polity))
        })
        .filter_map(|planet| {
            let slots = yard_slots(data, galaxy, economy, polities, fleets, planet.id);
            let queued = fleets.orders_at(planet.id).count() as u32;
            let free = slots.min(limit).saturating_sub(queued);
            (free > 0).then_some((planet.id, free))
        })
        .collect()
}

impl<'a> Hand<'a> {
    pub fn new(queue: &'a mut CommandQueue, polity: PolityId) -> Self {
        Self {
            queue,
            polity,
            map: None,
        }
    }

    /// Bei geschlossenen Grenzen prüft die Hand jeden Marschbefehl wie der Kern und
    /// erteilt keinen, den er ablehnte.
    pub fn with_map(
        mut self,
        galaxy: &'a Galaxy,
        diplomacy: &'a Diplomacy,
        data: &GameData,
    ) -> Self {
        if data.diplomacy.levers.closed_borders {
            self.map = Some(Map {
                galaxy,
                diplomacy,
                open: diplomacy.access_map(galaxy, data, self.polity),
            });
        }
        self
    }

    /// Nähme der Kern einen Marschbefehl dieser Flotte nach `to` an? Ohne Karte (offene
    /// Grenzen) immer.
    pub fn may_move(&self, fleet: &Fleet, to: SystemId) -> bool {
        self.map.as_ref().is_none_or(|map| map.admits(fleet, to))
    }

    fn issue(&mut self, command: SimCommand) -> bool {
        self.queue.push(self.polity, CommandSource::Ai, command);
        true
    }

    /// Schickt eine Flotte in ein System, wenn sie nicht schon dort liegt oder dorthin
    /// unterwegs ist. Wer kämpft oder sich sammelt, nimmt keinen Marschbefehl an.
    pub fn move_fleet(&mut self, fleet: &Fleet, to: SystemId) -> bool {
        if !fleet.is_ready() || destination(fleet) == to || !self.may_move(fleet, to) {
            return false;
        }
        self.issue(SimCommand::MoveFleet {
            fleet: fleet.id,
            to,
        })
    }

    /// Wie [`Hand::move_fleet`], aber auf einem Weg, der die Systeme meidet, für die
    /// `avoid` gilt ([`waypoint`]): Die Flotte fährt Etappe um Etappe. Unterwegs gilt der
    /// Weg ab dem nächsten System.
    pub fn move_fleet_around(
        &mut self,
        galaxy: &Galaxy,
        open: &[bool],
        fleet: &Fleet,
        to: SystemId,
        avoid: impl Fn(SystemId) -> bool,
    ) -> bool {
        let from = fleet.route.first().copied().unwrap_or(fleet.system);
        let roads = super::military::roads_from(galaxy, open, fleet.system);
        let step = waypoint(galaxy, &roads, from, to, avoid);
        self.move_fleet(fleet, step)
    }

    /// Gibt einer Flotte ihren Auftrag (Wache, Blockade, Kaperfahrt, Geleitschutz).
    pub fn set_stance(&mut self, fleet: &Fleet, stance: Stance) -> bool {
        if fleet.stance == stance {
            return false;
        }
        self.issue(SimCommand::SetStance {
            fleet: fleet.id,
            stance,
        })
    }

    /// Stehende Befehle einer Flotte für Gefechte.
    pub fn set_orders(&mut self, fleet: &Fleet, formation: Formation, doctrine: Doctrine) -> bool {
        if fleet.formation == formation && fleet.doctrine == doctrine {
            return false;
        }
        self.issue(SimCommand::SetFleetOrders {
            fleet: fleet.id,
            formation,
            doctrine,
        })
    }

    /// Vereinigt zwei eigene Flotten, die einsatzbereit und ohne Marschbefehl im selben
    /// System liegen.
    pub fn merge(&mut self, from: &Fleet, into: &Fleet) -> bool {
        let fits = |fleet: &Fleet| fleet.is_ready() && fleet.route.is_empty();
        if from.id == into.id || !fits(from) || !fits(into) || from.system != into.system {
            return false;
        }
        self.issue(SimCommand::MergeFleets {
            from: from.id,
            into: into.id,
        })
    }

    /// Befiehlt einer Flotte den Rückzug aus dem Gefecht, in dem sie steht.
    pub fn retreat(&mut self, fleet: &Fleet, battles: &Battles) -> bool {
        let Some((battle, side)) = battles.of_fleet(fleet.id) else {
            return false;
        };
        if !fleet.in_battle || battle.combatants[side].retreating || battle.finished {
            return false;
        }
        self.issue(SimCommand::Retreat { fleet: fleet.id })
    }

    /// Bestellt bei der Werft einer Welt ein Schiff der Klasse; den Entwurf wählt die
    /// Werft. Der Aufrufer nimmt die Welt aus [`free_yards`] und prüft, dass die
    /// Gemeinschaft einen Entwurf der Klasse beherrscht.
    pub fn build_class(&mut self, planet: PlanetId, class: ShipClass) -> bool {
        self.issue(SimCommand::BuildClass { planet, class })
    }

    /// Streicht einen eigenen Bauauftrag.
    pub fn cancel_build(&mut self, order: &BuildOrder) -> bool {
        if order.polity != self.polity {
            return false;
        }
        self.issue(SimCommand::CancelBuild { order: order.id })
    }

    /// Legt Schiffe einer Flotte still. Sie muss ohne Marschbefehl und außerhalb eines
    /// Gefechts in einem System mit eigener Werft liegen (`at_yard`, siehe [`has_yard`]).
    pub fn lay_up(&mut self, fleet: &Fleet, ships: Vec<ShipId>, at_yard: bool) -> bool {
        if ships.is_empty()
            || !at_yard
            || fleet.in_battle
            || !fleet.route.is_empty()
            || ships.iter().any(|ship| fleet.ship(*ship).is_none())
        {
            return false;
        }
        self.issue(SimCommand::LayUpShips {
            fleet: fleet.id,
            ships,
        })
    }

    /// Lässt eine Flotte einen Planeten in ihrem System belagern.
    pub fn begin_siege(&mut self, sieges: &Sieges, fleet: &Fleet, planet: PlanetId) -> bool {
        if sieges.assign.get(&fleet.id) == Some(&planet) || !fleet.is_docked() {
            return false;
        }
        self.issue(SimCommand::BeginSiege {
            fleet: fleet.id,
            planet,
        })
    }

    /// Stehende Befehle einer eigenen Belagerung.
    pub fn siege_orders(&mut self, sieges: &Sieges, planet: PlanetId, orders: SiegeOrders) -> bool {
        let Some(siege) = sieges.siege(planet) else {
            return false;
        };
        if siege.attacker != self.polity
            || siege.orders == orders
            || orders.focus as usize >= siege.zones.len()
        {
            return false;
        }
        self.issue(SimCommand::SetSiegeOrders { planet, orders })
    }

    /// Hebt eine eigene Belagerung auf.
    pub fn lift_siege(&mut self, planet: PlanetId) -> bool {
        self.issue(SimCommand::LiftSiege { planet })
    }

    /// Schifft Reguläre einer eigenen Welt auf eine Flotte in deren System ein.
    pub fn embark(&mut self, fleet: &Fleet, planet: PlanetId, strength: f64, days: u16) -> bool {
        if strength.is_nan() || strength <= 0.0 || fleet.in_battle || !fleet.is_docked() {
            return false;
        }
        self.issue(SimCommand::EmbarkTroops {
            fleet: fleet.id,
            planet,
            strength,
            supply_days: days,
        })
    }

    /// Setzt eingeschiffte Verbände einer Flotte an Land.
    pub fn land(&mut self, fleet: &Fleet, planet: PlanetId, strength: f64) -> bool {
        if strength.is_nan() || strength <= 0.0 || !fleet.is_docked() {
            return false;
        }
        self.issue(SimCommand::LandTroops {
            fleet: fleet.id,
            planet,
            strength,
        })
    }

    /// Haltung der Garnison einer eigenen Welt und ob ihre Geschütze schweigen.
    pub fn garrison_orders(
        &mut self,
        defense: &PlanetDefense,
        planet: PlanetId,
        posture: Posture,
        hold_fire: bool,
    ) -> bool {
        if defense.posture == posture && defense.hold_fire == hold_fire {
            return false;
        }
        self.issue(SimCommand::SetGarrisonOrders {
            planet,
            posture,
            hold_fire,
        })
    }

    /// Übergibt eine belagerte eigene Welt.
    pub fn capitulate(&mut self, planet: PlanetId) -> bool {
        self.issue(SimCommand::Capitulate { planet })
    }

    /// Setzt das Ausbauziel der Verteidigung einer eigenen Welt.
    pub fn defense_plan(
        &mut self,
        defense: &PlanetDefense,
        planet: PlanetId,
        plan: DefensePlan,
    ) -> bool {
        if defense.plan == plan {
            return false;
        }
        self.issue(SimCommand::SetDefensePlan { planet, plan })
    }

    /// Setzt den Anteil der Staatseinnahmen, der in die Forschung geht.
    pub fn research_share(&mut self, entry: &PolityResearch, share: f64, max: f64) -> bool {
        let share = share.clamp(0.0, max);
        if (share - entry.budget_share).abs() <= 1e-9 {
            return false;
        }
        self.issue(SimCommand::SetResearchBudget { share })
    }

    /// Setzt das Forschungsziel; `None` gibt die Wahl an die Automatik zurück.
    pub fn research_target(&mut self, entry: &PolityResearch, tech: Option<u16>) -> bool {
        let unchanged = match tech {
            Some(tech) => !entry.auto && entry.target == Some(tech),
            None => entry.auto,
        };
        if unchanged {
            return false;
        }
        self.issue(SimCommand::SetResearchTarget { tech })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::military::roads_from;
    use crate::ids::FleetId;
    use crate::siege::orbit::testing::{FOE, ME, Scene};

    /// Ein System, das (nach der Mehrheit seiner Bevölkerung) der Gemeinschaft gehört.
    fn system_of(scene: &Scene, polity: PolityId) -> SystemId {
        let seat = scene.state.polities.get(polity).capital.unwrap();
        scene.state.galaxy.planet(seat).system
    }

    #[test]
    fn a_waypoint_goes_around_avoided_systems_where_a_detour_exists() {
        let scene = Scene::new();
        let galaxy = &scene.state.galaxy;
        let open = vec![true; galaxy.systems.len()];
        let (from, to) = (system_of(&scene, ME), system_of(&scene, FOE));
        let direct = galaxy.shortest_path(from, to, |_| true).unwrap();
        assert!(direct.len() >= 3, "{direct:?}");
        // Nichts zu meiden: das Ziel selbst.
        assert_eq!(waypoint(galaxy, &open, from, to, |_| false), to);
        // Ein Gegner steht auf dem kürzesten Weg: Das Etappenziel liegt auf einem Weg,
        // der ihn umgeht, und der Marschbefehl dorthin berührt ihn nicht.
        let blocked = direct[1];
        let step = waypoint(galaxy, &open, from, to, |system| system == blocked);
        if galaxy
            .shortest_path(from, to, |system| system != blocked)
            .is_some()
        {
            let route = galaxy.shortest_path(from, step, |_| true).unwrap();
            assert!(!route.contains(&blocked), "{route:?}");
        } else {
            assert_eq!(step, to);
        }
        // Das Ziel selbst wird nie gemieden.
        assert_eq!(waypoint(galaxy, &open, from, to, |system| system == to), to);
    }

    #[test]
    fn with_closed_borders_the_hand_issues_only_moves_the_core_would_accept() {
        let mut scene = Scene::new();
        let (home, foe) = (system_of(&scene, ME), system_of(&scene, FOE));
        let third = system_of(&scene, PolityId(2));
        scene.place(0, home);
        let state = &scene.state;
        let fleet = state.fleets.get(FleetId(0)).unwrap();
        let mut queue = CommandQueue::default();
        // Offene Grenzen: Die Hand prüft nichts.
        let hand = Hand::new(&mut queue, ME).with_map(&state.galaxy, &state.diplomacy, &scene.data);
        assert!(hand.may_move(fleet, third) && hand.may_move(fleet, foe));
        // Geschlossene Grenzen: Ins Gebiet des Kriegsgegners darf die Flotte, in das einer
        // dritten Gemeinschaft ohne Durchfahrt nicht; der Befehl unterbleibt.
        let mut closed = scene.data.clone();
        closed.diplomacy.levers.closed_borders = true;
        let mut hand = Hand::new(&mut queue, ME).with_map(&state.galaxy, &state.diplomacy, &closed);
        assert!(!state.diplomacy.may_enter(ME, Some(PolityId(2))));
        assert!(!hand.may_move(fleet, third));
        assert!(!hand.move_fleet(fleet, third));
        assert!(hand.may_move(fleet, home));
        let open = state.diplomacy.access_map(&state.galaxy, &closed, ME);
        let reachable = state
            .galaxy
            .shortest_path(home, foe, |system| open[system.index()])
            .is_some();
        assert_eq!(hand.may_move(fleet, foe), reachable);
        assert!(queue.pending.is_empty());
        // Wer in einem System steht, das ihm nicht offensteht, darf durch das Gebiet
        // desselben Besitzers hinaus.
        assert!(!open[third.index()]);
        let roads = roads_from(&state.galaxy, &open, third);
        assert!(roads[third.index()]);
        assert!(state.galaxy.systems.iter().all(|system| {
            roads[system.index()]
                == (open[system.index()]
                    || state.galaxy.system_owner(system.id) == Some(PolityId(2)))
        }));
        assert_eq!(roads_from(&state.galaxy, &open, home), open);
    }
}
