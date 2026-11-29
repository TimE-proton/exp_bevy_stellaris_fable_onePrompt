//! Formate für Rümpfe, Module, Schiffsentwürfe und Technologien, dazu die aus einem
//! Entwurf abgeleiteten Kennwerte.

use crate::ids::GoodId;
use serde::{Deserialize, Serialize};

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub enum ShipClass {
    Fighter,
    Corvette,
    Frigate,
    #[default]
    Cruiser,
    Battleship,
    Carrier,
}

impl ShipClass {
    pub const ALL: [ShipClass; 6] = [
        ShipClass::Fighter,
        ShipClass::Corvette,
        ShipClass::Frigate,
        ShipClass::Cruiser,
        ShipClass::Battleship,
        ShipClass::Carrier,
    ];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub fn label(self) -> &'static str {
        match self {
            ShipClass::Fighter => "Jäger",
            ShipClass::Corvette => "Korvette",
            ShipClass::Frigate => "Fregatte",
            ShipClass::Cruiser => "Kreuzer",
            ShipClass::Battleship => "Schlachtschiff",
            ShipClass::Carrier => "Träger",
        }
    }

    pub fn plural(self) -> &'static str {
        match self {
            ShipClass::Fighter => "Jäger",
            ShipClass::Corvette => "Korvetten",
            ShipClass::Frigate => "Fregatten",
            ShipClass::Cruiser => "Kreuzer",
            ShipClass::Battleship => "Schlachtschiffe",
            ShipClass::Carrier => "Träger",
        }
    }

    /// Großkampfschiffe: Ihr Verlust wiegt für die Moral doppelt.
    pub fn is_capital(self) -> bool {
        matches!(
            self,
            ShipClass::Cruiser | ShipClass::Battleship | ShipClass::Carrier
        )
    }
}

/// Zielvorlieben einer Rumpfklasse gegenüber jeder Klasse.
#[derive(Clone, Copy, Debug, Default, Deserialize)]
pub struct TargetWeights {
    pub fighter: f32,
    pub corvette: f32,
    pub frigate: f32,
    pub cruiser: f32,
    pub battleship: f32,
    pub carrier: f32,
}

impl TargetWeights {
    pub fn of(&self, class: ShipClass) -> f32 {
        match class {
            ShipClass::Fighter => self.fighter,
            ShipClass::Corvette => self.corvette,
            ShipClass::Frigate => self.frigate,
            ShipClass::Cruiser => self.cruiser,
            ShipClass::Battleship => self.battleship,
            ShipClass::Carrier => self.carrier,
        }
    }
}

/// `hulls.ron`
#[derive(Clone, Debug, Deserialize)]
pub struct HullDef {
    pub key: String,
    pub name: String,
    pub class: ShipClass,
    pub hull: f32,
    pub radius: f32,
    pub signature: f32,
    pub speed: f32,
    pub accel: f32,
    pub turn: f32,
    /// Anteil der Panzerung an Bug, jeder Flanke, Heck.
    pub armor_split: (f32, f32, f32),
    /// Rumpfsegmente für den Bau.
    pub segments: f32,
    pub build_days: u32,
    pub slots: u32,
    pub ammo: f32,
    pub fuel: f32,
    pub targets: TargetWeights,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WeaponKind {
    /// Trifft sofort; Trefferchance aus Nachführung und Zielgröße.
    Beam,
    /// Geschoss mit Flugzeit, braucht Munition.
    Kinetic,
    /// Lenkwaffe, abfangbar.
    Missile,
    /// Fängt Lenkwaffen und Jäger ab.
    PointDefense,
}

#[derive(Clone, Debug, Deserialize)]
pub struct WeaponDef {
    pub kind: WeaponKind,
    pub damage: f32,
    pub range: f32,
    /// Sekunden zwischen zwei Schüssen.
    pub cooldown: f32,
    /// Nachführung in rad/s.
    pub tracking: f32,
    /// Geschwindigkeit des Geschosses oder der Lenkwaffe.
    #[serde(default)]
    pub speed: f32,
    /// Streuung in rad.
    #[serde(default)]
    pub spread: f32,
    /// Munition je Schuss.
    #[serde(default)]
    pub ammo: f32,
    /// Drehrate einer Lenkwaffe in rad/s.
    #[serde(default)]
    pub turn: f32,
    /// Strukturpunkte einer Lenkwaffe gegen Punktverteidigung.
    #[serde(default)]
    pub shot_hp: f32,
    #[serde(default = "one")]
    pub vs_shield: f32,
    #[serde(default = "one")]
    pub vs_armor: f32,
    #[serde(default = "one")]
    pub vs_hull: f32,
}

impl WeaponDef {
    /// Schaden je Sekunde ohne Ausfälle und Fehlschüsse.
    pub fn dps(&self) -> f32 {
        self.damage / self.cooldown.max(0.05)
    }
}

#[derive(Clone, Debug, Deserialize)]
pub enum ModuleKind {
    Engine {
        thrust: f32,
    },
    Reactor {
        output: f32,
    },
    Tank {
        fuel: f32,
    },
    Magazine {
        ammo: f32,
    },
    Shield {
        capacity: f32,
        regen: f32,
    },
    Armor {
        points: f32,
    },
    Weapon(WeaponDef),
    Hangar {
        /// Entwurf der Bordjäger.
        craft: String,
        count: u32,
        #[serde(skip)]
        craft_id: u16,
    },
}

/// `modules.ron`
#[derive(Clone, Debug, Deserialize)]
pub struct ModuleDef {
    pub key: String,
    pub name: String,
    pub kind: ModuleKind,
    /// Strukturpunkte des Moduls selbst.
    pub hp: f32,
    /// Strombedarf.
    pub power: f32,
    #[serde(default)]
    pub cost: Vec<(String, f32)>,
    #[serde(default)]
    pub tech: Option<String>,
    #[serde(skip)]
    pub cost_ids: Vec<(GoodId, f32)>,
    #[serde(skip)]
    pub tech_id: Option<u16>,
}

impl ModuleDef {
    pub fn weapon(&self) -> Option<&WeaponDef> {
        match &self.kind {
            ModuleKind::Weapon(weapon) => Some(weapon),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct DesignModule {
    pub module: String,
    /// Mittelachse des Feuerwinkels in Grad vom Bug.
    #[serde(default)]
    pub facing: f32,
    /// Breite des Feuerwinkels in Grad.
    #[serde(default = "full_circle")]
    pub arc: f32,
    #[serde(skip)]
    pub module_id: u16,
}

/// Seite eines Schiffs, von der ein Treffer kommt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Facing {
    Front = 0,
    Right = 1,
    Rear = 2,
    Left = 3,
}

/// Aus Rumpf und Modulen abgeleitete Kennwerte eines Entwurfs.
#[derive(Clone, Debug, Default)]
pub struct DesignStats {
    pub class: ShipClass,
    pub hull: f32,
    pub shield: f32,
    pub shield_regen: f32,
    /// Panzerung je Seite: Bug, Steuerbord, Heck, Backbord.
    pub armor: [f32; 4],
    pub speed: f32,
    pub accel: f32,
    pub turn: f32,
    pub radius: f32,
    pub signature: f32,
    pub power_output: f32,
    pub power_draw: f32,
    pub ammo: f32,
    pub fuel: f32,
    /// Bauteile vom Markt, einschließlich der Bordjäger.
    pub parts: Vec<(GoodId, f32)>,
    /// Bauwert in Credits zu Richtpreisen; Maß für Kosten und Kampfwert.
    pub value: f64,
    pub build_days: u32,
    /// Reichweite der Waffengruppe, die den meisten Schaden bringt; bei Trägern der
    /// Abstand, den sie halten, solange sie Jäger haben.
    pub main_range: f32,
    /// Reichweite der eigenen Waffen (ohne Jäger).
    pub gun_range: f32,
    /// Anteil der Feuerkraft, der zur Seite wirken kann (0..1): Maß dafür, wie sehr
    /// sich eine Breitseite lohnt.
    pub broadside: f32,
    /// Zahl und Entwurf der Bordjäger.
    pub fighters: u32,
    pub craft: Option<u16>,
    /// Alle Technologien, die der Entwurf voraussetzt.
    pub techs: Vec<u16>,
}

/// `designs.ron`
#[derive(Clone, Debug, Deserialize)]
pub struct DesignDef {
    pub key: String,
    pub name: String,
    pub hull: String,
    #[serde(default)]
    pub tech: Option<String>,
    pub modules: Vec<DesignModule>,
    #[serde(skip)]
    pub hull_id: u16,
    #[serde(skip)]
    pub stats: DesignStats,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum TechBranch {
    Economy,
    Propulsion,
    Weapons,
    Defense,
    Ground,
}

impl TechBranch {
    pub const ALL: [TechBranch; 5] = [
        TechBranch::Economy,
        TechBranch::Propulsion,
        TechBranch::Weapons,
        TechBranch::Defense,
        TechBranch::Ground,
    ];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub fn label(self) -> &'static str {
        match self {
            TechBranch::Economy => "Wirtschaft",
            TechBranch::Propulsion => "Antrieb",
            TechBranch::Weapons => "Waffen",
            TechBranch::Defense => "Verteidigung",
            TechBranch::Ground => "Bodenkrieg",
        }
    }
}

/// Aufschlag durch eine Technologie (0.08 = +8 %).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub enum TechEffect {
    Yield(f64),
    FreighterSpeed(f64),
    FleetSpeed(f64),
    ShipSpeed(f64),
    WeaponDamage(f64),
    WeaponRange(f64),
    Shields(f64),
    Armor(f64),
    Hull(f64),
    GroundAttack(f64),
    GroundDefense(f64),
    Research(f64),
}

impl TechEffect {
    /// Höhe des Aufschlags, gleich welcher Art.
    pub fn amount(self) -> f64 {
        match self {
            TechEffect::Yield(amount)
            | TechEffect::FreighterSpeed(amount)
            | TechEffect::FleetSpeed(amount)
            | TechEffect::ShipSpeed(amount)
            | TechEffect::WeaponDamage(amount)
            | TechEffect::WeaponRange(amount)
            | TechEffect::Shields(amount)
            | TechEffect::Armor(amount)
            | TechEffect::Hull(amount)
            | TechEffect::GroundAttack(amount)
            | TechEffect::GroundDefense(amount)
            | TechEffect::Research(amount) => amount,
        }
    }

    /// Beschriftung für Listen, z. B. „Ausstoß der Werke".
    pub fn label(self) -> &'static str {
        match self {
            TechEffect::Yield(_) => "Ausstoß der Werke",
            TechEffect::FreighterSpeed(_) => "Fahrt der Frachter",
            TechEffect::FleetSpeed(_) => "Fahrt der Flotten",
            TechEffect::ShipSpeed(_) => "Fahrt im Gefecht",
            TechEffect::WeaponDamage(_) => "Waffenschaden",
            TechEffect::WeaponRange(_) => "Waffenreichweite",
            TechEffect::Shields(_) => "Schilde",
            TechEffect::Armor(_) => "Panzerung",
            TechEffect::Hull(_) => "Rumpf",
            TechEffect::GroundAttack(_) => "Angriff am Boden",
            TechEffect::GroundDefense(_) => "Verteidigung am Boden",
            TechEffect::Research(_) => "Forschung",
        }
    }
}

/// `techs.ron`
#[derive(Clone, Debug, Deserialize)]
pub struct TechDef {
    pub key: String,
    pub name: String,
    pub branch: TechBranch,
    pub tier: u32,
    /// Forschungspunkte.
    pub cost: f64,
    #[serde(default)]
    pub requires: Vec<String>,
    #[serde(default)]
    pub effects: Vec<TechEffect>,
    #[serde(skip)]
    pub requires_ids: Vec<u16>,
}

/// `balance.ron: military`
#[derive(Clone, Debug, Deserialize)]
pub struct MilitaryBalance {
    pub starting_fleet: Vec<(String, u32)>,
    /// Sold der Besatzungen je Monat als Anteil am Bauwert der Schiffe.
    pub upkeep_per_month: f64,
    /// Ersatzteile für die Wartung je Monat, als Anteil der Bauteile jedes Schiffs.
    pub maintenance_per_month: f64,
    /// Anteil der Lücke zwischen ausgebliebenem Sold und Rückstand, der je Monat
    /// geschlossen wird (Glättung des Soldrückstands).
    pub arrears_smoothing: f32,
    pub yard_capital_per_slot: f64,
    /// Rüstungskapital, ab dem auf einer Welt eine Werft entsteht, und der Stand, unter
    /// dem eine bestehende Werft erlischt (höchstens der erste Wert).
    pub yard_open_capital: f64,
    pub yard_close_capital: f64,
    /// So viele Tage ruht ein Auftrag, dessen Welt keine Werft mehr hat, bevor er verfällt.
    pub yard_grace_days: u64,
    /// Aufschlag der Werft auf den Einkaufswert der Bauteile; Erlös der Rüstungsfirma.
    pub yard_fee: f64,
    /// So viele Aufträge nimmt die Werft einer Welt höchstens an.
    pub yard_queue: u32,
    pub repair_per_day: f32,
    pub repair_parts: f64,
    /// Anteil einer vollständigen Instandsetzung, der auf den Rumpf entfällt (0..1); der
    /// Rest entfällt auf die Module.
    pub repair_hull_share: f32,
    /// Anteil des Kampfwerts eines Schiffs, der an seinen Modulen hängt (0..1).
    pub module_weight: f32,
    /// Anteil des Bordvorrats, den eine Flotte im eigenen System je Tag nachfasst.
    pub resupply_per_day: f32,
    pub fuel_per_distance: f32,
    /// Anteil des Tankinhalts, den eine Flotte je Tag verbraucht, an dem sie in einem
    /// System liegt, statt zu marschieren.
    pub fuel_per_day: f32,
    pub dry_speed: f32,
    pub ammo_goods: f64,
    pub fuel_goods: f64,
    pub hull_good: String,
    pub ammo_good: String,
    /// Moralabzug der Besatzungen bei vollem Soldrückstand (Skala 0..100).
    pub morale_per_arrears: f32,
    /// Tage, die eine Flotte nach dem Abzug aus einem Gefecht braucht, um sich zu sammeln.
    pub regroup_days: u64,
    /// Tage Waffenruhe nach einem Friedensschluss: So lange erklären die beiden einander
    /// keinen neuen Krieg. Mindestens die Sammelfrist.
    pub truce_days: u64,
    /// Zuwachs der Kriegsmüdigkeit (0..100), wenn eine Gemeinschaft in einem Gefecht den
    /// Bauwert ihrer gesamten Flotte verlöre; kleinere Verluste zählen anteilig.
    pub weariness_per_navy_lost: f64,
    /// Anteil am Bauwert der gesamten Flotte, dessen Verlust in einem verlorenen Gefecht
    /// als schwere Niederlage gilt, und der Faktor, um den dann die Kurse fallen.
    pub heavy_defeat_share: f64,
    pub defeat_shock: f64,
    /// Anteil, um den ein Trümmerfeld je Monat verblasst.
    pub debris_fade_per_month: f32,
    /// Anteil der Bauteile eines stillgelegten Schiffs, den der Staat am Markt des
    /// Werftsystems verkauft.
    pub layup_salvage: f64,
    /// Kontertabelle, 6 × 6 in der Reihenfolge von [`ShipClass::ALL`]: wie gut die Klasse
    /// der Zeile gegen die Klasse der Spalte bei gleichem Bauwert abschneidet (1 =
    /// gleichwertig). Lesen mit [`MilitaryBalance::counter_of`].
    pub counter: Vec<Vec<f32>>,
    /// Stellschrauben der KI-Führung in militärischen Dingen.
    pub ai: MilitaryAiBalance,
    #[serde(skip)]
    pub starting_fleet_ids: Vec<(u16, u32)>,
    /// Bauwert der Startflotte in Credits: der Maßstab, an dem Verluste mindestens
    /// gemessen werden.
    #[serde(skip)]
    pub starting_fleet_value: f64,
    #[serde(skip)]
    pub hull_good_id: GoodId,
    #[serde(skip)]
    pub ammo_good_id: GoodId,
    /// Stärkepunkte je Credit Kampfwert: so gewählt, dass eine unversehrte Startflotte
    /// `fleets.start_strength` erreicht.
    #[serde(skip)]
    pub strength_per_value: f64,
}

impl MilitaryBalance {
    /// Wie gut `class` gegen `enemy` abschneidet (1 = gleichwertig).
    pub fn counter_of(&self, class: ShipClass, enemy: ShipClass) -> f32 {
        self.counter[class.index()][enemy.index()]
    }
}

/// `balance.ron: military.ai`: wie die KI-Gemeinschaften rüsten und ihre Flotten führen.
#[derive(Clone, Debug, Deserialize)]
pub struct MilitaryAiBalance {
    /// Anteil der laufenden Staatseinnahmen, den Sold und Wartung der Flotte im Frieden
    /// kosten sollen.
    pub peace_share: f64,
    /// Bedrohung zählt, was fremde Flotten innerhalb so vieler Sprünge um eigene Systeme
    /// an Bauwert zeigen.
    pub threat_jumps: u32,
    /// Flotten von Gemeinschaften, mit denen Krieg herrscht, wiegen in der Bedrohung so
    /// viel schwerer.
    pub war_weight: f64,
    /// Aufschlag auf den Zielanteil je ganzer eigener Flotte, um die die bedrohlichste
    /// fremde die eigene übertrifft (höchstens zwei).
    pub threat_gain: f64,
    /// Faktor auf den Zielanteil, solange Krieg herrscht.
    pub war_factor: f64,
    /// Obergrenze des Zielanteils.
    pub max_share: f64,
    /// So viele Monate Sold und Wartung hält eine Gemeinschaft, die rüstet, zusätzlich als
    /// Rücklage: Bestellt wird nur, solange die Rücklage gefüllt ist.
    pub reserve_months: f64,
    /// Anteil dessen, was der Haushalt nach allen Ansprüchen im Mittel übrig lässt, den
    /// neue Schiffe (laufende Kosten und Bau) binden dürfen.
    pub room_use: f64,
    /// Abschlag für eine Klasse, aus der die eigene Flotte schon ganz bestünde: Erst wenn
    /// eine Klasse nach der Kontertabelle um mehr als das besser ist, baut die KI nur sie.
    pub mix_weight: f64,
    /// Geschätztes Kräfteverhältnis, ab dem sich eine Flotte einem Eindringling stellt.
    pub defend_odds: f64,
    /// Geschätztes Kräfteverhältnis, ab dem eine Flotte angreift.
    pub offensive_odds: f64,
    /// Kräfteverhältnis im laufenden Gefecht, unter dem die Flotte den Rückzug befiehlt.
    pub retreat_odds: f64,
    /// Vorrat (Munition oder Treibstoff, 0..1), unter dem eine Flotte abbricht und nach
    /// Hause geht.
    pub break_off_supply: f32,
    /// Anteil am Bauwert bei Beginn einer Unternehmung, nach dessen Verlust sie abbricht.
    pub break_off_loss: f64,
    /// Vorrat und Zustand, mit dem eine Flotte ihren Stützpunkt wieder verlässt.
    pub ready_supply: f32,
    /// Anteil des Tanks, den der Hinweg zu einem Angriffsziel höchstens kosten darf.
    pub offensive_reach: f32,
    /// Aufschlag auf die eigene Kampfkraft je Stufe Vorsprung in Waffen und Verteidigung
    /// (im Mittel beider Zweige) gegenüber der Schätzung des Gegners.
    pub tech_edge: f64,
    /// Im Krieg zählt eine Technologie, die einen neuen Schiffsentwurf freischaltet, bei
    /// der Wahl des Forschungsziels um diesen Faktor mehr.
    pub research_design_bonus: f64,
    /// Faktor auf den Forschungsetat je Monat, in dem der Haushalt nicht aufgeht.
    pub research_cut: f64,
    /// Monate mit Soldrückstand im Frieden, nach denen die KI Schiffe stilllegt.
    pub layup_after_months: u32,
    /// Im Frieden bestellt die KI erst wieder, wenn so viele Monate lang kein Sold
    /// ausblieb und kein Schiff stillgelegt wurde.
    pub quiet_months: u32,
    /// Nach einer Stilllegung bestellt die KI im Frieden so viele Monate lang nichts.
    pub layup_quiet_months: u32,
    /// Über so viele Monate mittelt die KI träge, was sie auf lange Sicht einnimmt. An
    /// diesem Mittel misst sie, ob eine Flotte auf Dauer zu groß ist: Einen Einbruch von
    /// einigen Monaten sitzt sie aus, statt Schiffe stillzulegen.
    pub revenue_memory_months: u32,
    /// Die Rüstung bemisst ihr Ziel an den schwächsten Monaten: am Mittel dieses Anteils
    /// der Monate mit den geringsten Einnahmen unter den letzten zwölf.
    pub lean_share: f64,
    /// Gegner im Umkreis so vieler Sprünge um ein Angriffsziel zählen zu dem, was die
    /// Flotte dort erwartet.
    pub response_jumps: u32,
    /// Eine fremde Flotte, mit der die eigene im Gefecht stand, sucht sie so viele Tage
    /// lang nicht wieder auf.
    pub rematch_days: u64,
    /// Dasselbe für eine Flotte, die im Gefecht nur ausgewichen ist (niemand verlor
    /// etwas): Sie lässt sich nicht stellen.
    pub elusive_days: u64,
    /// Nach einem Angriff, der vor einem stärkeren Gegner aufgegeben wurde, beginnt die
    /// Gemeinschaft so viele Tage lang keinen neuen.
    pub caution_days: u64,
    /// Belagerung und Verteidigung der Welten.
    pub siege: SiegeAiBalance,
}

/// Ausbauziel einer Klasse von Welten im Verteidigungsplan der KI.
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct DefenseRow {
    pub stations: u8,
    pub guns: u8,
    pub shield: u8,
    pub bunkers: u8,
    /// Reguläre als Vielfaches der Miliz.
    pub regulars: f32,
    pub depot_days: u16,
}

/// `balance.ron: military.ai.siege`: wie die KI-Gemeinschaften belagern und ihre Welten
/// verteidigen.
#[derive(Clone, Debug, Deserialize)]
pub struct SiegeAiBalance {
    /// Geschätztes Kräfteverhältnis gegen alles, was im Umkreis des Ziels eingreifen
    /// kann, ab dem ein Feldzug gegen eine Welt beginnt.
    pub odds: f64,
    /// Anteil des Tanks, den der Weg vom nächsten eigenen Hafen zum Ziel höchstens
    /// kosten darf.
    pub reach: f32,
    /// Findet die Gemeinschaft im Krieg `widen_days` Tage lang kein Ziel, sucht sie
    /// weiter: bis `reach_wide` des Tanks und ab dem Kräfteverhältnis `odds_wide`.
    pub widen_days: u64,
    pub reach_wide: f32,
    pub odds_wide: f64,
    /// Faktor auf den Wert einer Hauptwelt bei der Zielwahl.
    pub capital_bonus: f64,
    /// Truppen für einen Sturm: dieses Vielfache der geschätzten Verteidiger an der
    /// Oberfläche; für die Besatzung dieses Vielfache der Besatzungstruppe.
    pub storm_ratio: f64,
    pub occupation_margin: f64,
    /// Nachschub in Tagen, den die Truppen beim Einschiffen mitnehmen.
    pub supply_days: u16,
    /// So viele Tage wartet ein Feldzug höchstens auf Truppen und Treibstoff.
    pub muster_days: u64,
    /// Tankinhalt, mit dem die Flotte ihren letzten Hafen vor dem Ziel verlässt.
    pub sail_fuel: f32,
    /// Stationen greift die Flotte nur an, wenn ihre Feuerkraft sie in so vielen Tagen
    /// niederkämpft.
    pub station_days: f64,
    /// Rumpfanteil, den ein Weg die Flotte höchstens kosten darf.
    pub hull_limit: f64,
    /// Kosten eines Wegs, in Anteilen der Beute: je Tag, je verlorenem Anteil der
    /// Truppe, je verlorenem Anteil der Beute, je verlorenem Rumpfanteil.
    pub day_cost: f64,
    /// Dazu je Tag der Sold und die Wartung der belagernden Flotte, geteilt durch den
    /// Wert der Beute, mal diesem Gewicht: Eine Flotte, die über dem Ziel liegt, fehlt
    /// überall sonst.
    pub upkeep_weight: f64,
    pub loss_weight: f64,
    pub prize_weight: f64,
    pub hull_weight: f64,
    /// Faktor auf die Kosten je Tag, wenn Entsatz droht.
    pub haste: f64,
    /// Der laufende Weg gilt um diesen Anteil billiger: So kippt die Wahl nicht täglich.
    pub stick: f64,
    /// Ab diesem eigenen Anteil an den Betrieben der Welt kein Flächenbeschuss.
    pub area_stake_max: f64,
    /// So oft kehrt ein Feldzug zum Auftanken oder Truppenholen heim und kommt wieder.
    pub sorties: u32,
    /// Eine aufgegebene Belagerung wird so viele Tage lang nicht wieder versucht, nach
    /// jedem weiteren Scheitern am selben Ziel ein Vielfaches davon.
    pub retry_days: u64,
    /// Truppen, die nach dem Ende eines Feldzugs noch an Bord sind, gehen so viele Tage
    /// danach im nächsten eigenen Hafen an Land, auch im Krieg.
    pub land_after_days: u64,
    /// Geplündert wird, wenn die Staatskasse weniger als so viele Monate Flottenkosten deckt
    /// oder die Flotte im Soldrückstand ist; sonst, wenn die Raublust der Haltung (Gewicht
    /// der Beute mal fehlende Vertragstreue, mal 0,5 bis 1,5 nach dem Wagemut) und der
    /// Groll gegen den Verteidiger (`sack_grudge`, wenn er eigenes Vermögen vernichtet hat)
    /// zusammen `sack_greed` erreichen. Nie, wo die Gemeinschaft selbst mehr als
    /// `area_stake_max` der Betriebe hält.
    pub sack_below_months: f64,
    pub sack_greed: f64,
    pub sack_grudge: f64,
    /// Geplündert wird nur, was wenigstens so viele Monatseinnahmen der Gemeinschaft
    /// einbrächte: Um ein paar hundert Credits nimmt niemand Narbe und Groll in Kauf.
    pub sack_min_months: f64,
    /// Die Beute wiegt bei der Wahl des Wegs nur 1 − `prize_ruthless` × Raublust.
    pub prize_ruthless: f64,
    /// Anteil der Plätze der Hauptflotte, für den die Gemeinschaft im Krieg Truppen
    /// bereithält.
    pub expedition_share: f64,
    /// Anteil der planmäßigen Garnison des Sammelplatzes, der beim Einschiffen bleibt.
    pub garrison_keep: f64,
    /// Sold und Unterhalt der Verteidigung sollen höchstens diesen Anteil der
    /// Staatseinnahmen kosten.
    pub defense_share: f64,
    /// Übersteigt schon der Unterhalt dessen, was steht, so viele Monate in Folge den
    /// Etat, plant die KI auch Anlagen ab, die stehen.
    pub dismantle_after_months: u32,
    /// Eine Welt gilt als bedroht, wenn ein Kriegsgegner oder eine fremde Grenze
    /// höchstens so viele Sprünge entfernt liegt.
    pub defense_jumps: u32,
    /// Ausbauziele: Hauptwelt, bedrohte Welt, übrige Welten.
    pub defense_capital: DefenseRow,
    pub defense_exposed: DefenseRow,
    pub defense_interior: DefenseRow,
    /// Im Frieden gilt von Anlagen und Regulären der Ausbauziele nur dieser Anteil.
    pub defense_peace: f64,
    /// Unter so vielen Tagen Vorrat schweigen die Geschütze einer belagerten Welt.
    pub hold_fire_days: f64,
    /// In die Tiefe gestaffelt wird, wenn die Verteidiger an der Oberfläche weniger als
    /// dieses Vielfache der gelandeten Truppe zählen.
    pub deep_ratio: f64,
    /// Kräfteverhältnis, ab dem eine Flotte den Orbit einer belagerten eigenen Welt
    /// streitig macht.
    pub relief_odds: f64,
    /// Übergabe: Nur Gemeinschaften, deren Standhaftigkeit unter diesem Wert liegt
    /// (0..1), übergeben eine Welt; die anderen halten bis zum Ende.
    pub capitulate_resolve: f64,
    /// Aus Hunger: Die Vorräte sind leer, und von der Garnison bei Beginn steht weniger
    /// als dieser Anteil.
    pub capitulate_garrison: f64,
    /// Überrannt: Das Zentrum ist verloren, im Untergrund sitzt niemand, und die
    /// gelandete Truppe übertrifft die Verteidiger an der Oberfläche um dieses Vielfache.
    pub capitulate_ratio: f64,
    /// Ihre Hauptwelt übergibt nur eine Gemeinschaft, deren Standhaftigkeit unter diesem
    /// Wert liegt (0..1).
    pub capitulate_capital_resolve: f64,
}

/// Drei Werte je Doktrin: offensiv, ausgewogen, defensiv.
pub type PerDoctrine = (f32, f32, f32);

/// `balance.ron: battle`
#[derive(Clone, Debug, Deserialize)]
pub struct BattleBalance {
    pub dt: f32,
    pub spawn_radius: f32,
    pub exit_radius: f32,
    pub time_limit: f32,
    pub grid_cell: f32,
    pub sensor_range: f32,
    pub retarget_every: f32,
    pub command_every: f32,
    pub beam_signature_weight: f32,
    pub module_damage: f32,
    pub reactor_breach: f64,
    pub morale_start: f32,
    pub morale_per_weariness: f32,
    pub morale_hull_loss: f32,
    pub morale_friend_lost: f32,
    pub morale_enemy_lost: f32,
    pub morale_radius: f32,
    pub morale_rear_factor: f32,
    pub morale_break: f32,
    pub retreat_ratio: PerDoctrine,
    pub range_keep: PerDoctrine,
    pub fuel_per_second: f32,
    pub formation_spacing: f32,
    /// Gemeinsamer Faktor auf jeden Schaden gegen Schiffe: das Tempo der Gefechte.
    pub damage_scale: f32,
    /// Trefferchance der Punktverteidigung gegen Lenkwaffen.
    pub point_defense_hit: f64,
    /// Aufschlag auf Rumpfschaden durch Treffer ins Heck.
    pub rear_hull_factor: f32,
    /// Moralpunkte je Sekunde, um die ein Schreck (Verluste, Treffer von achtern) abklingt.
    pub morale_shock_recovery: f32,
    /// Größter Moralabzug, wenn die eigene Seite hoffnungslos unterlegen ist.
    pub morale_outlook: f32,
    /// Rückzug, wenn so viel vom Anfangswert verloren ist (je Doktrin) …
    pub retreat_loss: PerDoctrine,
    /// … und die eigene Stärke nicht um diesen Faktor über der des Gegners liegt.
    pub retreat_unless_ahead: f32,
    /// Fliehende Schiffe springen nach so vielen Sekunden aus dem Gefecht.
    pub jump_out_time: f32,
    /// Umlauf der Breitseitenflotten als Anteil ihrer Fahrt, und wie stark der Mittelpunkt
    /// des Gefechts zur Feldmitte zurückgezogen wird (1/s).
    pub orbit_share: f32,
    pub center_pull: f32,
    /// Sekunden, die ein Jäger beim Träger braucht, um Munition und Treibstoff aufzufüllen.
    pub rearm_time: f32,
    /// Abstand, den Träger zum Gegner halten wollen (als ihre Hauptreichweite).
    pub carrier_standoff: f32,
    /// Eine Partei, die so viele Sekunden nicht mehr durch die Schilde des Gegners kam,
    /// bricht das Gefecht ab.
    pub stalemate_time: f32,
    /// Ein Gegner, der in so vielen Sekunden durch die Schilde kam, setzt einer Partei zu:
    /// Richtet sie selbst nichts mehr aus, weicht sie allein (sonst gilt es als Patt).
    pub stalemate_pressure: f32,
    /// Ab diesem Verhältnis von Seiten- zu Bugfeuer zeigt ein Schiff dem Ziel die Breitseite
    /// (und eine Flotte umkreist den Gegner); darunter fährt es mit dem Bug voran.
    pub broadside_min: f32,
    /// Winkel zwischen Bug und Ziel in der Breitseite, in Grad.
    pub broadside_angle: f32,
    // --- Module und Ausfälle ---
    pub module_hits: ModuleHitWeights,
    /// Ein zerstörtes Magazin kostet diesen Anteil des höchsten Rumpfs.
    pub magazine_blast: f32,
    /// Ein zerstörter Tank lässt diesen Anteil des Treibstoffs auslaufen.
    pub tank_leak: f32,
    /// Unter diesem Zustand (Anteil der Strukturpunkte) feuert eine Waffe langsamer …
    pub damaged_weapon_below: f32,
    /// … um diesen Faktor auf die Nachladezeit.
    pub damaged_weapon_cooldown: f32,
    /// Fahrt ohne Treibstoff als Anteil der Höchstfahrt.
    pub dry_speed: f32,
    // --- Moral ---
    /// Gewicht des Schrecks (und Auftriebs), wenn ein Schiff dieser Größe verloren geht.
    pub loss_shock: LossShock,
    // --- Waffen und Ziele ---
    /// Gewicht der Zielgröße bei der Trefferchance der Punktverteidigung.
    pub point_defense_signature_weight: f32,
    /// Bis zu dieser Zielgröße (signature) gilt ein Schiff als klein: Punktverteidigung
    /// beschießt es, Fregatten gehen ihm entgegen.
    pub small_signature: f32,
    /// Unter dieser Zielgröße verschwenden Lenkwaffen und träge Türme keinen Schuss.
    pub tiny_signature: f32,
    /// Türme mit weniger Nachführung (rad/s) gelten als träge.
    pub slow_tracking: f32,
    /// Die Punktverteidigung nimmt kleinere Ziele zuerst: Entfernung mal
    /// (1 + dieser Wert × Zielgröße).
    pub point_defense_size_bias: f32,
    pub targeting: TargetScoring,
    // --- Bewegung ---
    pub range_bands: RangeBands,
    pub flanking: Flanking,
    /// So weit (vom eigenen Platz) gehen Fregatten kleinen Angreifern entgegen.
    pub frigate_leash: f32,
    /// Jäger fliegen mindestens mit diesem Anteil ihrer Höchstfahrt.
    pub fighter_min_speed: f32,
    // --- Träger ---
    /// Sekunden bis zum ersten Start und zwischen zwei Starts je Hangar.
    pub first_launch: f32,
    pub launch_interval: f32,
    /// Sekunden, die ein Jäger nach einem Anflug geradeaus weiterfliegt.
    pub breakaway_time: f32,
    // --- Bewertung ---
    /// Kampfwert eines Schiffs: Bauwert mal (dieser Sockel + Rest × Rumpfzustand).
    pub value_hull_floor: f32,
}

/// Gewichte, mit denen ein Rumpftreffer ein Modul trifft, je Art und getroffener Seite.
#[derive(Clone, Debug, Deserialize)]
pub struct ModuleHitWeights {
    pub engine_rear: f32,
    pub engine: f32,
    pub weapon_front: f32,
    pub weapon: f32,
    pub hangar: f32,
    pub reactor: f32,
    pub shield: f32,
    pub magazine: f32,
    pub tank: f32,
}

/// Wie stark ein Verlust die Moral in der Nähe bewegt, je Größe des Schiffs.
#[derive(Clone, Debug, Deserialize)]
pub struct LossShock {
    pub fighter: f32,
    pub escort: f32,
    pub capital: f32,
}

/// Bewertung der Ziele bei der Zielwahl.
#[derive(Clone, Debug, Deserialize)]
pub struct TargetScoring {
    /// Aufschlag für angeschlagene Ziele (mal verlorenem Rumpfanteil).
    pub damaged: f32,
    pub routing: f32,
    pub disabled: f32,
    /// Bonus für das bisherige Ziel: Es wird nicht ständig gewechselt.
    pub keep: f32,
    /// Feste Streuung je Paar, damit nicht alle dasselbe Ziel wählen.
    pub jitter: f32,
}

/// Reichweitenkontrolle der Flotte, als Anteile des gewünschten Abstands.
#[derive(Clone, Debug, Deserialize)]
pub struct RangeBands {
    /// Weiter weg: heran.
    pub approach: f32,
    /// Näher: Abstand nehmen (außer offensiv) …
    pub back_off: f32,
    /// … und noch näher: mit voller Fahrt.
    pub urgent: f32,
    /// Fahrt beim gemächlichen Abstandnehmen, als Anteil der Flottenfahrt.
    pub back_off_speed: f32,
}

/// Wie Korvetten flankieren.
#[derive(Clone, Debug, Deserialize)]
pub struct Flanking {
    /// Weiter als so weit vom Ziel bleiben Korvetten im Verband, solange die Flotte nicht
    /// im Gefecht ist (Strecke).
    pub engage_distance: f32,
    /// Angriffspunkt hinter dem Ziel, als Anteil der Hauptreichweite.
    pub reach: f32,
    /// Seitlicher Abstand beim Umgehen, als Anteil der Hauptreichweite.
    pub wide: f32,
}

/// Ein Wert je Forschungszweig.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BranchWeights {
    pub economy: f64,
    pub propulsion: f64,
    pub weapons: f64,
    pub defense: f64,
    pub ground: f64,
}

impl BranchWeights {
    /// Alle Zweige gleich: als Faktor ohne Wirkung.
    pub const EVEN: BranchWeights = BranchWeights {
        economy: 1.0,
        propulsion: 1.0,
        weapons: 1.0,
        defense: 1.0,
        ground: 1.0,
    };

    /// [`BranchWeights::EVEN`], für fehlende Angaben in Datendateien und Spielständen.
    pub fn even() -> Self {
        Self::EVEN
    }

    pub fn of(&self, branch: TechBranch) -> f64 {
        match branch {
            TechBranch::Economy => self.economy,
            TechBranch::Propulsion => self.propulsion,
            TechBranch::Weapons => self.weapons,
            TechBranch::Defense => self.defense,
            TechBranch::Ground => self.ground,
        }
    }

    /// Die fünf Werte in der Reihenfolge von [`TechBranch::ALL`].
    pub fn values(&self) -> [f64; 5] {
        TechBranch::ALL.map(|branch| self.of(branch))
    }
}

/// `balance.ron: research`
#[derive(Clone, Debug, Deserialize)]
pub struct ResearchBalance {
    /// Anteil der laufenden Staatseinnahmen, mit dem eine Gemeinschaft beginnt, deren
    /// Vorlage keinen eigenen nennt.
    pub budget_share: f64,
    /// Höchster Anteil, den eine Gemeinschaft einstellen kann.
    pub max_budget_share: f64,
    /// Forschungspunkte je ausgegebenem Credit bei einer Milliarde Einwohnern.
    pub efficiency: f64,
    /// Wie stark die Bevölkerung zählt (0 = gar nicht, 1 = proportional).
    pub population_exponent: f64,
    /// Größter Nachlass auf eine Technologie, die Gemeinschaften in Kontakt erkennbar
    /// beherrschen.
    pub spillover_max: f64,
    /// Sprünge im Routennetz, nach denen das Gewicht eines Nachbarn halbiert ist.
    pub spillover_half_hops: f64,
    /// Vorlieben der automatischen Zielwahl im Frieden und im Krieg.
    pub auto_peace: BranchWeights,
    pub auto_war: BranchWeights,
    /// KI: Faktor auf den üblichen Etat ihrer Vorlage, solange sie im Krieg steht
    /// (gedeckelt bei `max_budget_share`).
    pub ai_war_factor: f64,
    /// Einblick in fremde Forschung (0..1) ohne jede Verflechtung.
    pub intel_base: f32,
    /// Einblick, den Besitz an den Betrieben der anderen höchstens verschafft.
    pub intel_ties_max: f32,
    /// Anteil an den Betrieben der anderen, ab dem dieser Einblick erreicht ist.
    pub intel_ties_share: f64,
    /// Anteil, um den Einblick aus Ereignissen je Monat auf das Niveau der Verflechtung
    /// zurückfällt.
    pub intel_decay: f32,
    /// Einblick (0..1), den ein Gefecht jeder der beiden Seiten in die Forschung der
    /// anderen verschafft.
    pub intel_per_battle: f32,
    /// Größte Unschärfe einer Schätzung in Stufen nach oben und nach unten.
    pub estimate_spread: u8,
    /// Wahrscheinlichkeit je Monat, dass ein Betrachter eine weitere Stufe bestätigt, die
    /// eine fremde Gemeinschaft in einem Zweig schon beherrscht.
    pub sighting_per_month: f64,
}

fn one() -> f32 {
    1.0
}

fn full_circle() -> f32 {
    360.0
}
