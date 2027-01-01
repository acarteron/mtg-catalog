use mtg_oracle::ir::*;
use mtg_oracle::{Face, Lexicon, is_creature_type, parse_face};

fn lexicon() -> Lexicon {
    let mut l = Lexicon::default();
    for t in [
        "Creature \u{2014} Goblin Elf Soldier",
        "Creature \u{2014} Zombie Wolf Spirit",
        "Basic Land \u{2014} Forest",
    ] {
        l.add_type_line(t);
    }
    l
}

fn parse(type_line: &str, text: &str) -> Result<Vec<Ability>, String> {
    let face = Face {
        name: "Test Card, the First",
        type_line,
        text,
    };
    parse_face(&face, &lexicon()).map_err(|e| format!("{e:?}"))
}
fn creature(text: &str) -> Vec<Ability> {
    parse("Creature \u{2014} Elf", text).unwrap_or_else(|e| panic!("{text}: {e}"))
}
fn spell(text: &str) -> Vec<Effect> {
    match parse("Instant", text)
        .unwrap_or_else(|e| panic!("{text}: {e}"))
        .remove(0)
    {
        Ability::Spell(e) => e,
        other => panic!("not a spell ability: {other:?}"),
    }
}
fn refused(type_line: &str, text: &str) {
    if let Ok(a) = parse(type_line, text) {
        panic!("should be refused: {text}\n{a:?}");
    }
}
fn kw(name: &str) -> Ability {
    Ability::Keyword(Keyword {
        name: name.into(),
        arg: KeywordArg::None,
    })
}
fn creatures() -> Filter {
    Filter {
        qualities: vec![Quality::Type(CardType::Creature)],
        ..Filter::default()
    }
}
fn target(filter: Filter) -> Object {
    Object::Target {
        min: Amount::N(1),
        max: Amount::N(1),
        filter,
    }
}

#[test]
fn no_text_is_no_ability() {
    assert_eq!(creature(""), vec![]);
    assert_eq!(
        creature("({T}: Add {G}.)"),
        vec![],
        "reminder text carries no rule"
    );
}

#[test]
fn keywords_simple_list_and_with_argument() {
    assert_eq!(
        creature("Flying, first strike"),
        vec![kw("flying"), kw("first strike")]
    );
    let ward = Ability::Keyword(Keyword {
        name: "ward".into(),
        arg: KeywordArg::Cost(vec![Cost::Mana(vec!["2".into()])]),
    });
    assert_eq!(creature("Ward {2}"), vec![ward]);
    let crew = Ability::Keyword(Keyword {
        name: "crew".into(),
        arg: KeywordArg::Number(Amount::N(3)),
    });
    assert_eq!(
        parse("Artifact \u{2014} Vehicle", "Crew 3").unwrap(),
        vec![crew]
    );
}

#[test]
fn dies_trigger_draws() {
    assert_eq!(
        creature("When this creature dies, draw a card."),
        vec![Ability::Triggered {
            trigger: Trigger::Object {
                subject: Object::This,
                events: vec![ObjectEvent::Dies],
                batched: false
            },
            condition: None,
            effects: vec![Effect::Draw(Player::You, Amount::N(1))],
            limits: vec![],
        }]
    );
}

#[test]
fn card_name_and_short_name_mean_this() {
    let long = creature("When Test Card, the First dies, draw a card.");
    assert_eq!(long, creature("When Test Card dies, draw a card."));
    assert_eq!(long, creature("When this creature dies, draw a card."));
}

#[test]
fn damage_to_any_target() {
    assert_eq!(
        spell("Test Card deals 3 damage to any target."),
        vec![Effect::Damage {
            source: Object::This,
            amount: Amount::N(3),
            to: Object::AnyTarget
        }]
    );
}

#[test]
fn it_is_the_previous_object_and_not_a_new_target() {
    let t = target(creatures());
    assert_eq!(
        spell("Tap target creature. It doesn't untap during its controller's next untap step."),
        vec![
            Effect::Tap(t.clone()),
            Effect::SkipNextUntap(Object::Same(Box::new(t)))
        ]
    );
}

#[test]
fn it_without_antecedent_is_refused() {
    refused("Instant", "Destroy it.");
}

#[test]
fn verb_without_subject_keeps_the_previous_player() {
    assert_eq!(
        spell("Target player draws two cards and loses 2 life."),
        vec![
            Effect::Draw(Player::Target, Amount::N(2)),
            Effect::LoseLife(Player::Same(Box::new(Player::Target)), Amount::N(2)),
        ]
    );
}

#[test]
fn activated_with_costs_and_limit() {
    assert_eq!(
        creature("{1}{G}, {T}, Sacrifice this creature: Draw a card. Activate only as a sorcery."),
        vec![Ability::Activated {
            cost: vec![
                Cost::Mana(vec!["1".into(), "G".into()]),
                Cost::Tap,
                Cost::Sacrifice(Object::This),
            ],
            effects: vec![Effect::Draw(Player::You, Amount::N(1))],
            limits: vec![Limit::SorcerySpeed],
        }]
    );
}

#[test]
fn lord_excludes_itself() {
    let goblins = Filter {
        other: true,
        qualities: vec![Quality::Subtype("goblin".into())],
        controller: Some(Controller::You),
        ..Filter::default()
    };
    assert_eq!(
        creature("Other Goblins you control get +1/+1 and have haste."),
        vec![Ability::Static {
            condition: None,
            effects: vec![
                Static::Pump(
                    Object::All(goblins.clone()),
                    Pt {
                        power: Signed::N(1),
                        toughness: Signed::N(1)
                    }
                ),
                Static::Grant(Object::All(goblins), vec![kw("haste")]),
            ],
        }]
    );
}

#[test]
fn pump_until_end_of_turn_is_an_effect_and_not_a_static() {
    assert_eq!(
        spell("Target creature gets +3/+3 until end of turn."),
        vec![Effect::Continuous {
            effect: Static::Pump(
                target(creatures()),
                Pt {
                    power: Signed::N(3),
                    toughness: Signed::N(3)
                }
            ),
            duration: Duration::EndOfTurn,
        }]
    );
    refused("Instant", "Target creature gets +3/+3.");
    refused(
        "Enchantment",
        "Target creature gets +3/+3 until end of turn.",
    );
}

#[test]
fn modal_gathers_its_bullets() {
    assert_eq!(
        spell("Choose one \u{2014}\n\u{2022} Draw a card.\n\u{2022} You gain 3 life."),
        vec![Effect::Modal {
            min: 1,
            max: 1,
            modes: vec![
                vec![Effect::Draw(Player::You, Amount::N(1))],
                vec![Effect::GainLife(Player::You, Amount::N(3))],
            ],
        }]
    );
}

#[test]
fn one_unknown_mode_refuses_the_whole_card() {
    refused(
        "Instant",
        "Choose one \u{2014}\n\u{2022} Draw a card.\n\u{2022} Frobnicate the moon.",
    );
}

#[test]
fn trailing_words_are_never_ignored() {
    refused("Instant", "Draw a card for each creature you control.");
    refused("Creature", "Flying as long as the moon is full");
    refused(
        "Instant",
        "Create X 1/1 green Elf creature tokens, where X is your age.",
    );
}

#[test]
fn unknown_subtype_is_refused() {
    refused("Creature", "Other Frobnicators you control get +1/+1.");
}

#[test]
fn ambiguous_adjective_on_alternatives_is_refused() {
    refused("Instant", "Destroy target black artifact or creature.");
}

#[test]
fn alternatives_and_negation() {
    let Effect::Destroy {
        what: Object::Target { filter, .. },
        ..
    } = spell("Destroy target artifact or enchantment.").remove(0)
    else {
        panic!()
    };
    assert_eq!(
        filter.qualities,
        vec![Quality::AnyOf(vec![
            Quality::Type(CardType::Artifact),
            Quality::Type(CardType::Enchantment)
        ])]
    );
    let Effect::Destroy {
        what: Object::Target { filter, .. },
        ..
    } = spell("Destroy target nonblack creature an opponent controls.").remove(0)
    else {
        panic!()
    };
    assert!(
        filter
            .qualities
            .contains(&Quality::Not(Box::new(Quality::Color('B'))))
    );
    assert_eq!(filter.controller, Some(Controller::Opponent));
}

#[test]
fn creates_tokens() {
    assert_eq!(
        spell("Create two 1/1 green Elf creature tokens with trample."),
        vec![Effect::CreateToken {
            who: Player::You,
            amount: Amount::N(2),
            tapped: false,
            token: Token {
                name: None,
                stats: Some((Amount::N(1), Amount::N(1))),
                qualities: vec![
                    Quality::Color('G'),
                    Quality::Subtype("elf".into()),
                    Quality::Type(CardType::Creature),
                ],
                abilities: vec![kw("trample")],
            },
        }]
    );
}

#[test]
fn granted_quoted_ability_is_parsed_too() {
    let a = parse(
        "Enchantment \u{2014} Aura",
        "Enchanted creature has \"{T}: Draw a card.\"",
    )
    .unwrap();
    let Ability::Static { effects, .. } = &a[0] else {
        panic!("{a:?}")
    };
    let Static::Grant(Object::Enchanted, inner) = &effects[0] else {
        panic!("{effects:?}")
    };
    assert!(matches!(inner[0], Ability::Activated { .. }));
    refused(
        "Enchantment \u{2014} Aura",
        "Enchanted creature has \"{T}: Frobnicate.\"",
    );
}

#[test]
fn optional_then_if_you_do() {
    let e = spell("You may discard a card. If you do, draw a card.");
    assert!(matches!(&e[0], Effect::May(_)));
    assert_eq!(
        e[1],
        Effect::If(
            Condition::Did,
            vec![Effect::Draw(Player::You, Amount::N(1))]
        )
    );
    refused("Instant", "Draw a card. If you do, draw a card.");
}

#[test]
fn effect_line_on_a_permanent_is_refused() {
    refused("Creature \u{2014} Elf", "Draw a card.");
}

#[test]
fn errors_name_the_line_and_the_stopping_point() {
    let face = Face {
        name: "X",
        type_line: "Instant",
        text: "Draw a card.\nDraw a card twice over.",
    };
    let e = parse_face(&face, &lexicon()).unwrap_err();
    assert_eq!(e.len(), 1);
    assert_eq!(e[0].line, "Draw a card twice over.");
    assert!(e[0].at.starts_with("twice"), "{:?}", e[0]);
}

#[test]
fn same_input_same_output() {
    let t = "When this creature enters, target opponent discards a card.\nTrample";
    assert_eq!(creature(t), creature(t));
}

#[test]
fn it_after_a_token_or_a_card_is_not_the_source() {
    refused(
        "Creature",
        "When this creature enters, create a 1/1 green Elf creature token. It gains haste until end of turn.",
    );
    refused(
        "Creature",
        "When this creature enters, draw a card. It gains haste until end of turn.",
    );
}

#[test]
fn comma_after_a_trigger_does_not_start_a_list() {
    let a = creature(
        "Whenever another creature enters, Goblins you control get +1/+1 until end of turn.",
    );
    let Ability::Triggered {
        trigger:
            Trigger::Object {
                subject: Object::Triggering(f),
                ..
            },
        ..
    } = &a[0]
    else {
        panic!("{a:?}")
    };
    assert_eq!(f.qualities, vec![Quality::Type(CardType::Creature)]);
}

#[test]
fn list_of_three_types() {
    let e = spell("Destroy all artifacts, creatures, and enchantments.");
    let Effect::Destroy {
        what: Object::All(f),
        ..
    } = &e[0]
    else {
        panic!("{e:?}")
    };
    assert!(matches!(&f.qualities[0], Quality::AnyOf(q) if q.len() == 3));
}

#[test]
fn cant_attack_or_block_is_both() {
    let a = parse(
        "Enchantment \u{2014} Aura",
        "Enchanted creature can't attack or block.",
    )
    .unwrap();
    assert_eq!(
        a,
        vec![Ability::Static {
            condition: None,
            effects: vec![Static::CantAttackOrBlock(Object::Enchanted)]
        }]
    );
}

#[test]
fn a_spell_has_no_static_on_the_battlefield() {
    refused("Instant", "Creatures you control get +1/+1.");
    assert!(parse("Instant", "This spell can't be countered.\nDraw a card.").is_ok());
}

#[test]
fn that_must_be_followed_by_a_known_noun() {
    refused("Instant", "Tap target creature. Destroy that.");
}

#[test]
fn a_target_named_once_is_one_target() {
    let creature = target(creatures());
    let same = Object::Same(Box::new(creature.clone()));
    let until = |effect| Effect::Continuous {
        effect,
        duration: Duration::EndOfTurn,
    };
    let one = Pt {
        power: Signed::N(1),
        toughness: Signed::N(1),
    };
    assert_eq!(
        spell("Target creature gets +1/+1 and gains haste until end of turn. Untap it."),
        vec![
            until(Static::Pump(creature.clone(), one)),
            until(Static::Grant(same.clone(), vec![kw("haste")])),
            Effect::Untap(same.clone()),
        ]
    );
    let hit = |source, to| Effect::Damage {
        source,
        amount: Amount::N(2),
        to,
    };
    assert_eq!(
        spell("Target creature deals 2 damage to you and each opponent."),
        vec![
            hit(creature, Object::Player(Player::You)),
            hit(same, Object::Player(Player::EachOpponent)),
        ]
    );
}

#[test]
fn every_subtype_of_the_rules_is_known() {
    let face = Face {
        name: "Cannonade",
        type_line: "Instant",
        text: "Cannonade deals 2 damage to each non-Pirate creature.",
    };
    assert!(parse_face(&face, &Lexicon::default()).is_err());
    assert!(parse_face(&face, Lexicon::known()).is_ok());
    assert!(is_creature_type("pirate") && is_creature_type("elf"));
    assert!(!is_creature_type("forest") && !is_creature_type("aura"));
}
