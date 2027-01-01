//! The intermediate representation: what a card says, not how it is executed.
//!
//! The engine consumes this and nothing else. It never sees Oracle text.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq)]
pub enum Ability {
    Keyword(Keyword),
    /// The instructions of an instant or sorcery.
    Spell(Vec<Effect>),
    Activated {
        cost: Vec<Cost>,
        effects: Vec<Effect>,
        limits: Vec<Limit>,
    },
    Triggered {
        trigger: Trigger,
        /// Intervening "if": checked on trigger AND on resolution (CR 603.4).
        condition: Option<Condition>,
        effects: Vec<Effect>,
        limits: Vec<Limit>,
    },
    Static {
        condition: Option<Condition>,
        effects: Vec<Static>,
    },
    AdditionalCost(Vec<Cost>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Keyword {
    pub name: String,
    pub arg: KeywordArg,
}

#[derive(Clone, Debug, PartialEq)]
pub enum KeywordArg {
    None,
    Cost(Vec<Cost>),
    Number(Amount),
    Filter(Filter),
    Quality(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Amount {
    N(i32),
    X,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Cost {
    Mana(Vec<String>),
    Tap,
    Untap,
    Loyalty(i32),
    LoyaltyX,
    PayLife(Amount),
    Sacrifice(Object),
    Discard(Amount),
    DiscardThis,
    DiscardHand,
    Exile(Object),
    RemoveCounters(Amount, String),
    TapObjects(Object),
    ReturnToHand(Object),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Limit {
    SorcerySpeed,
    OncePerTurn,
    YourTurn,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Player {
    You,
    Target,
    TargetOpponent,
    Each,
    EachOpponent,
    EachOther,
    Defending,
    /// The player named by the trigger (damaged, or whose step it is).
    Triggering,
    ControllerOf(Box<Object>),
    /// The player already named earlier in the same ability. NOT a second target.
    Same(Box<Player>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Object {
    This,
    /// This card in a zone other than the battlefield: the ability works from there.
    ThisIn(Zone),
    /// The object that caused the trigger.
    Triggering(Filter),
    ThisOrTriggering(Filter),
    /// "it" / "that creature": the object already named earlier in the same ability. NOT a second
    /// target.
    Same(Box<Object>),
    Target {
        min: Amount,
        max: Amount,
        filter: Filter,
    },
    /// Chosen on resolution, without targeting.
    Choose(Amount, Filter),
    All(Filter),
    Enchanted,
    Equipped,
    AnyTarget,
    Player(Player),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CardType {
    Artifact,
    Battle,
    Creature,
    Enchantment,
    Instant,
    Land,
    Planeswalker,
    Sorcery,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Kind {
    #[default]
    Permanent,
    Spell,
    Card,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Controller {
    You,
    NotYou,
    Opponent,
    TargetPlayer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Zone {
    YourGraveyard,
    AnyGraveyard,
    YourHand,
    YourLibrary,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Quality {
    Color(char),
    Colorless,
    Multicolored,
    Supertype(String),
    Token,
    Tapped,
    Untapped,
    Attacking,
    Blocking,
    Type(CardType),
    Subtype(String),
    Keyword(String),
    Counter(String),
    Power(Cmp, i32),
    Toughness(Cmp, i32),
    ManaValue(Cmp, i32),
    Not(Box<Quality>),
    AnyOf(Vec<Quality>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cmp {
    AtMost,
    Exactly,
    AtLeast,
}

/// Every quality must hold (alternatives are an explicit `AnyOf`).
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct Filter {
    pub kind: Kind,
    /// Excludes the source of the ability.
    pub other: bool,
    pub qualities: Vec<Quality>,
    pub controller: Option<Controller>,
    pub zone: Option<Zone>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Condition {
    Controls(Amount, Filter),
    ControlsNone(Filter),
    Kicked,
    YourTurn,
    LifeAtLeast(i32),
    LifeAtMost(i32),
    HandEmpty,
    ThisIs(Quality),
    GraveyardAtLeast(i32),
    /// "If you do": the optional instruction just before was carried out.
    Did,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Trigger {
    Object {
        subject: Object,
        events: Vec<ObjectEvent>,
        /// "one or more": a single trigger for simultaneous events.
        batched: bool,
    },
    Casts(Player, Filter),
    CastThis,
    Chapter(Vec<u8>),
    GainsLife(Player),
    Draws(Player),
    YouAttack,
    BeginningOf(Step, Whose),
}

#[derive(Clone, Debug, PartialEq)]
pub enum ObjectEvent {
    Enters,
    Dies,
    Leaves,
    Attacks,
    Blocks,
    BecomesBlocked,
    BecomesTapped,
    BecomesUntapped,
    BecomesTarget,
    TurnedFaceUp,
    DealsDamageToPlayer { combat: bool, opponent: bool },
    DealsDamage { combat: bool },
    DealtDamage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Upkeep,
    Draw,
    Combat,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whose {
    Yours,
    Each,
    EachOpponents,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Duration {
    EndOfTurn,
    YourNextTurn,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pt {
    pub power: Signed,
    pub toughness: Signed,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Signed {
    N(i32),
    PlusX,
    MinusX,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub name: Option<String>,
    pub stats: Option<(Amount, Amount)>,
    pub qualities: Vec<Quality>,
    pub abilities: Vec<Ability>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Mana {
    /// Alternatives, each a list of symbols.
    OneOf(Vec<Vec<String>>),
    /// N mana, each of any color.
    AnyColor(Amount),
    /// N mana, all of one chosen color.
    AnyOneColor(Amount),
    CommanderIdentity,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    May(Vec<Effect>),
    If(Condition, Vec<Effect>),
    UnlessPays(Player, Vec<Cost>, Box<Effect>),
    Modal {
        min: usize,
        max: usize,
        modes: Vec<Vec<Effect>>,
    },
    AtNextUpkeep(Vec<Effect>),
    Pay(Vec<Cost>),
    Draw(Player, Amount),
    Discard {
        who: Player,
        amount: Amount,
        random: bool,
    },
    DiscardHand(Player),
    GainLife(Player, Amount),
    LoseLife(Player, Amount),
    Mill(Player, Amount),
    Scry(Amount),
    Surveil(Amount),
    AddMana(Player, Mana),
    CreateToken {
        who: Player,
        amount: Amount,
        tapped: bool,
        token: Token,
    },
    Damage {
        source: Object,
        amount: Amount,
        to: Object,
    },
    Destroy {
        what: Object,
        regenerate: bool,
    },
    Exile(Object),
    ReturnToHand(Object),
    ReturnToBattlefield {
        what: Object,
        tapped: bool,
        yours: bool,
    },
    Sacrifice(Player, Object),
    Tap(Object),
    Untap(Object),
    SkipNextUntap(Object),
    CounterSpell(Object),
    PutCounters {
        what: Object,
        amount: Amount,
        counter: String,
    },
    Continuous {
        effect: Static,
        duration: Duration,
    },
    GainControl {
        what: Object,
        duration: Option<Duration>,
    },
    Fight(Object, Object),
    Regenerate(Object),
    Attach(Object),
    Transform(Object),
    /// Search your library for cards, then shuffle.
    Search {
        amount: Amount,
        filter: Filter,
        to: SearchTo,
        reveal: bool,
    },
    Shuffle,
    PreventCombatDamage,
    ExtraTurn,
    /// A keyword action with no object: investigate, proliferate, monstrosity N...
    Action(String, Option<Amount>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchTo {
    Hand,
    Battlefield { tapped: bool },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Static {
    Pump(Object, Pt),
    Grant(Object, Vec<Ability>),
    CantAttack(Object),
    CantBlock(Object),
    CantAttackOrBlock(Object),
    CantBeBlocked(Object, Option<Filter>),
    BlocksOnly(Object, Filter),
    MustAttack(Object),
    CantBeCountered(Object),
    DoesntUntap(Object),
    EntersTapped(Object),
    EntersWithCounters(Object, Amount, String),
    NoMaximumHandSize,
    YouControl(Object),
    ExtraLandPerTurn,
    /// Spells you cast cost this much generic mana less (negative: more).
    CostChange(Filter, i32),
}
