use super::*;
use mhgu_sdk::equipment::modifiers::{
    condition::{Adjustment, Sample},
    defense::{self, Incoming},
    impact::{Hit, Phase, Reply},
    movement::{Art, Evade},
};

fn wearing(id: &str, tier: u16) -> State {
    let mut s = Snapshot::default();
    s.set_levels.insert(id.into(), tier);
    s.weapon_stats.insert(Stat::Attack, 300);
    State {
        gear: Gear::read(&s).unwrap(),
        ..State::default()
    }
}

fn sample() -> Sample {
    Sample {
        health: 100,
        max_health: 100,
        engaged: true,
        drawn: true,
        ..Sample::default()
    }
}

#[test]
fn timed_series_use_distinct_start_and_end_flags() {
    let mut outfit = Snapshot::default();
    outfit.set_levels.insert("s982".into(), 1);
    outfit.set_levels.insert("s926".into(), 1);
    let gear = Gear::read(&outfit).unwrap();
    assert!(gear.observes_hits());
    assert!(!wearing("s1253", 1).gear.observes_hits());
    let mut s = State {
        gear,
        ..State::default()
    };
    let mask = |id| timed(&outfit).find(|(_, key)| *key == id).unwrap().0;
    let (chain, scales) = (mask("s926"), mask("s982"));
    assert_eq!(chain & scales, 0);
    assert_eq!(s.tick(1.).active, 0);
    s.hits(target(1), 1);
    assert_eq!(s.tick(0.).active, chain);
    s.hits(target(1), 4);
    assert_eq!(s.tick(0.).active, chain | scales);
    assert_eq!(s.tick(301.).active, scales);
    s.damaged();
    s.land(target(1));
    assert_eq!(s.tick(1.).active, chain);
}

fn target(id: u16) -> Hit {
    Hit {
        spawn: MonsterSpawn {
            kind: 1,
            set_id: id,
            revision: 1,
        },
        attack: 12,
        large: true,
        position: [3., 4., 5.],
        ..Hit::default()
    }
}

fn roll() -> movement::Sample {
    movement::Sample {
        drawn: true,
        evade_drawn: true,
        evade: Evade::Roll,
        ..Default::default()
    }
}

impl State {
    fn observe(&mut self, s: Sample) -> Adjustment {
        let mut out = Adjustment::default();
        self.advance(&s, &mut out);
        out
    }

    fn tick(&mut self, elapsed: f32) -> Adjustment {
        self.observe(Sample {
            elapsed,
            ..sample()
        })
    }

    fn query(&mut self, h: Hit) -> Reply {
        let mut out = Reply::default();
        self.hit(&h, &mut out);
        out
    }

    fn land(&mut self, h: Hit) -> Reply {
        self.query(Hit {
            phase: Phase::Applied,
            amount: 1,
            ..h
        })
    }

    fn hits(&mut self, h: Hit, count: u8) {
        for _ in 0..count {
            self.tick(12.);
            self.land(h);
        }
    }
}

#[test]
fn critical_channels_are_replacements_and_physical_zone_is_scoped() {
    for (kind, normal, true_crit) in [
        (7, 1.20, 1.30),
        (8, 1.35, 1.525),
        (18, 1.35, 1.525),
        (17, 1.35, 1.525),
        (11, 1.30, 1.45),
        (13, 1.30, 1.45),
        (14, 1.25, 1.375),
        (0, 1.25, 1.375),
    ] {
        let mut s = Snapshot::default();
        s.equipment_models.insert(
            Slot::Weapon,
            equipment_newtype_core::content::Model {
                kind,
                registered: kind == 0,
                row: 1,
                variant: None,
                resource: 0,
            },
        );
        s.set_levels.insert("s916".into(), 1);
        assert!((Gear::read(&s).unwrap().critical_element - normal).abs() < 0.00001);
        s.set_levels.insert("s1004".into(), 1);
        assert!((Gear::read(&s).unwrap().critical_element - true_crit).abs() < 0.00001);
    }
    let h = target(1);
    assert_eq!(wearing("s1006", 1).query(h).critical_status, 1.30);
    assert_eq!(wearing("s1054", 1).query(h).critical_stagger, 1.30);
    for zone in [0, 1, 35, 36, 100] {
        let r = wearing("s1058", 1).query(Hit { hitzone: zone, ..h });
        assert_eq!(r.physical_pct, if matches!(zone, 1 | 35) { 120 } else { 0 });
        assert_eq!(r.critical_stagger, 0.);
    }
    for tier in 1..=2 {
        let expected = if tier == 1 { 105 } else { 112 };
        let mut venom = wearing("s623", tier);
        assert_eq!(venom.query(h).critical_status, 1.20);
        assert_eq!(venom.query(h).physical_pct, 0);
        assert_eq!(
            venom
                .query(Hit {
                    poisoned: true,
                    ..h
                })
                .physical_pct,
            expected
        );
        let mut crush = wearing("s625", tier);
        let part = Hit {
            breakable: true,
            ..h
        };
        assert_eq!(crush.query(h).part_break, 0.);
        assert_eq!(
            crush.query(part).part_break,
            if tier == 1 { 1.25 } else { 1.40 }
        );
        let broken = Hit {
            broken: true,
            ..part
        };
        assert_eq!(crush.query(broken).physical_pct, expected);
        assert_eq!(crush.query(broken).part_break, 0.);
        assert_eq!(
            crush
                .query(Hit {
                    fixed: true,
                    ..broken
                })
                .physical_pct,
            0
        );
        let mut flame = wearing("s633", tier);
        assert_eq!(flame.query(h).fire_zone_add, 0);
        assert_eq!(
            flame.query(Hit { fire: 1, ..h }).fire_zone_add,
            5 * tier as u8
        );
    }
}

#[test]
fn same_spawn_positive_damage_and_timing_gate_every_chain() {
    let mut s = wearing("s926", 1);
    let h = target(1);
    s.query(h);
    s.query(Hit {
        phase: Phase::Applied,
        ..h
    });
    s.land(Hit { large: false, ..h });
    s.query(Hit {
        phase: Phase::Blast,
        ..h
    });
    assert_eq!(s.tick(0.).affinity, 0);
    s.land(h);
    assert_eq!(s.tick(11.).affinity, 25);
    s.land(h);
    assert_eq!(s.chain.count, 1);
    s.tick(1.);
    s.land(h);
    assert_eq!(s.chain.count, 2);
    s.hits(h, 3);
    assert_eq!(s.tick(300.).affinity, 30);
    s.land(h);
    assert_eq!(s.fx.plays, [Fx::Chain]);
    s.land(target(2));
    assert_eq!(s.tick(301.).affinity, 0);
    s.land(h);
    assert_eq!(s.chain.count, 1);
}

#[test]
fn no_banking_while_empowered_and_no_passive_lightning_on_the_trigger() {
    let h = target(1);
    for (id, tier, hits, duration) in [
        ("s934", 1, 5, 20),
        ("s1048", 1, 6, 20),
        ("s1114", 1, 5, 15),
        ("s1114", 2, 5, 20),
    ] {
        let mut s = wearing(id, tier);
        s.hits(h, hits - 1);
        assert_eq!(s.query(h).thunder_add, 0);
        assert_eq!(s.power, 0.);
        s.hits(h, 1);
        let out = s.tick(0.);
        let hit = s.query(h);
        match id {
            "s934" => assert_eq!(hit.thunder_add, 10),
            "s1048" => {
                assert_eq!(out.skills, [87, 136]);
                assert_eq!(hit.physical_pct, 106);
            }
            _ => {
                assert_eq!(out.affinity, if tier == 2 { 15 } else { 0 });
                assert_eq!(hit.positive_critical, if tier == 2 { 140 } else { 135 });
            }
        }
        s.hits(h, 3);
        s.tick(duration as f32 * SECOND - 36.);
        assert_eq!(s.power, 0.);
        s.hits(h, hits - 1);
        assert_eq!(s.power, 0.);
        s.hits(h, 1);
        assert!(s.power > 0.);
    }
}

#[test]
fn repeated_healing_chains_use_the_weapon_class_and_restart_after_each_heal() {
    for (weapon, hits, heal) in [(7, 4, 20), (14, 5, 10), (0, 5, 10), (11, 6, 5), (18, 7, 5)] {
        let mut s = wearing("s1050", 1);
        s.gear.weapon = weapon;
        for _ in 0..2 {
            s.hits(target(1), hits - 1);
            assert_eq!(s.tick(0.).actions.heal, 0);
            s.hits(target(1), 1);
            assert_eq!(s.tick(0.).actions.heal, heal);
        }
        assert_eq!(s.fx.plays, [Fx::Hunger, Fx::Hunger]);
        assert_eq!(s.movement(&Default::default(), || 0).hunger_speed, 100);
        assert_eq!(
            s.movement(
                &movement::Sample {
                    engaged: true,
                    ..Default::default()
                },
                || 0
            )
            .hunger_speed,
            0
        );
    }
}

#[test]
fn scales_are_one_charge_and_pair_with_native_frenzy_recovery() {
    let h = target(1);
    let mut s = wearing("s982", 1);
    s.gear.infection = true;
    assert!(s.tick(0.).actions.infect);
    assert!(!s.tick(0.).actions.infect);
    s.hits(h, 5);
    assert!(s.scales);
    s.land(h);
    assert!(s.scales);
    let low = Sample {
        health: 80,
        ..sample()
    };
    s.observe(low);
    s.land(h);
    s.land(h);
    assert_eq!(s.observe(low).actions.heal, 20);
    assert!(!s.scales);
    let immune = Sample {
        frenzy: Frenzy::Overcome,
        ..low
    };
    s.observe(immune);
    assert!(s.scales);
    s.land(h);
    assert_eq!(s.observe(immune).actions.heal, 20);
    assert!(!s.scales);
    assert!(!s.tick(1.).actions.infect);
    s.land(h);
    assert!(s.tick(0.).actions.infect);
    let mut joined = wearing("s932", 1);
    joined.gear.infection = true;
    assert_eq!(joined.observe(immune).affinity, 15);
    assert_eq!(
        joined
            .observe(Sample {
                frenzy: Frenzy::Sick,
                ..low
            })
            .affinity,
        0
    );
}

#[test]
fn same_part_thunder_is_post_commit_with_cooldown_and_weapon_only_base() {
    let mut s = wearing("s1080", 1);
    let h = target(1);
    s.hits(h, 3);
    let part = Hit { part: 2, ..h };
    s.hits(part, 3);
    assert_eq!(s.query(part).extra_thunder, 0.);
    s.tick(12.);
    assert_eq!(s.land(part).extra_thunder, 360.);
    assert_eq!(s.land(part).extra_thunder, 0.);
    s.hits(part, 3);
    s.tick(300.);
    assert_eq!(s.land(part).extra_thunder, 0.);
    s.hits(part, 2);
    s.tick(12.);
    assert_eq!(s.land(part).extra_thunder, 360.);
    assert_eq!(
        s.fx.hits
            .iter()
            .filter(|(fx, _)| *fx == Fx::Thunder)
            .count(),
        2
    );
}

#[test]
fn thunder_warning_clears_on_a_new_part_spawn_or_timeout() {
    let h = target(1);
    for next in [Some(Hit { part: 1, ..h }), Some(target(2)), None] {
        let mut s = wearing("s1080", 1);
        s.hits(h, 3);
        assert_eq!(s.fx.hits, [(Fx::Lead, h.position)]);
        if let Some(next) = next {
            s.hits(next, 1);
        } else {
            s.tick(301.);
        }
        assert!(s.fx.hits.is_empty());
    }
}

#[test]
fn opener_is_consumed_only_on_contact_and_follows_the_entire_action() {
    let h = target(1);
    for tier in 1..=2 {
        let mut s = wearing("s619", tier);
        s.movement(&roll(), || 0);
        let value = if tier == 1 { 110 } else { 115 };
        assert_eq!(s.query(h).physical_pct, value);
        assert_eq!(s.query(Hit { fixed: true, ..h }).physical_pct, 0);
        s.land(h);
        assert_eq!(s.query(h).physical_pct, value);
        s.land(h);
        assert_eq!(s.tick(0.).actions.stamina, 10 * tier);
        assert_eq!(s.query(Hit { attack: 13, ..h }).physical_pct, 0);
        s.movement(&roll(), || 0);
        s.tick(240.);
        assert_eq!(s.query(Hit { attack: 13, ..h }).physical_pct, 0);
        let mut s = wearing("s1110", tier);
        s.observe(Sample {
            drawn: false,
            elapsed: 119.,
            ..sample()
        });
        s.stance(true);
        assert_eq!(s.query(h).physical_pct, 0);
        s.observe(Sample {
            drawn: false,
            elapsed: 120.,
            ..sample()
        });
        s.stance(true);
        s.tick(299.);
        let value = if tier == 1 { 120 } else { 135 };
        assert_eq!(s.query(h).physical_pct, value);
        assert_eq!(s.query(h).affinity, if tier == 1 { 0 } else { 20 });
        s.land(h);
        s.tick(12.);
        assert_eq!(s.query(h).physical_pct, value);
        assert_eq!(s.query(Hit { attack: 13, ..h }).physical_pct, 0);
        s.stance(false);
        assert_eq!(s.query(h).physical_pct, value);
        assert_eq!(s.fx.hits, [(Fx::Feather, h.position)]);
    }
}

#[test]
fn piercing_hits_keep_their_bonus_without_spending_the_next_roll() {
    let mut s = wearing("s619", 2);
    let first = target(1);
    let next = Hit {
        attack: 13,
        ..first
    };
    s.movement(&roll(), || 0);
    s.land(first);
    assert_eq!(s.tick(1.).actions.stamina, 20);
    s.movement(&roll(), || 0);
    s.land(first);
    assert_eq!(s.tick(1.).actions.stamina, 0);
    assert_eq!(s.query(next).physical_pct, 115);
    s.land(next);
    assert_eq!(s.tick(1.).actions.stamina, 20);
    assert_eq!(s.query(first).physical_pct, 115);
    assert_eq!(s.query(next).physical_pct, 115);
    s.clear();
    assert_eq!(s.query(first).physical_pct, 0);
}

#[test]
fn perfect_evades_are_distinct_from_action_completion_and_remember_the_last_attacker() {
    assert!(!wearing("s619", 2).gear.precise_evade());
    for tier in 1..=2 {
        let h = target(1);
        let other = target(2);
        let mut s = wearing("s1112", tier);
        assert!(s.gear.precise_evade());
        s.movement(&roll(), || 0);
        assert_eq!(s.land(h).extra_fixed, 0);
        s.evade(h.spawn);
        s.evade(other.spawn);
        assert_eq!(s.land(h).extra_fixed, 0);
        assert_eq!(s.land(other).extra_fixed, if tier == 1 { 50 } else { 90 });
        assert_eq!(s.tick(1.).actions.stamina, if tier == 1 { 0 } else { 20 });
        s.evade(other.spawn);
        assert_eq!(s.land(other).extra_fixed, 0);
        s.tick(299.);
        s.evade(h.spawn);
        s.tick(480.);
        assert_eq!(s.land(h).extra_fixed, 0);
        let mut gust = wearing("s627", tier);
        assert!(gust.gear.precise_evade());
        gust.evade(h.spawn);
        assert_eq!(gust.tick(1.).affinity, if tier == 1 { 20 } else { 30 });
        assert_eq!(
            gust.movement(&roll(), || 0).evade_cost_cut,
            if tier == 1 { 0 } else { 25 }
        );
        assert_eq!(gust.tick(899.).affinity, 0);
    }
    let mut haze = wearing("s1000", 1);
    assert!(haze.gear.precise_evade());
    let h = target(1);
    haze.evade(h.spawn);
    assert_eq!((haze.query(h).status, haze.target_weight_cut()), (1.2, 50));
    haze.tick(600.);
    assert_eq!(haze.query(h).status, 0.);
    assert_eq!(haze.target_weight_cut(), 0);
}

#[test]
fn resource_actions_are_single_use_and_specific_to_the_equipped_weapon() {
    for (weapon, sharpness, rounds, stamina) in [(7, 10, 0, 0), (13, 0, 2, 0), (17, 0, 0, 30)] {
        let mut s = wearing("s1108", 2);
        s.gear.weapon = weapon;
        s.stance(true);
        s.land(target(1));
        s.stance(false);
        s.stance(false);
        let sheathed = Sample {
            drawn: false,
            ..sample()
        };
        let action = s.observe(sheathed).actions;
        assert_eq!(
            (action.restore_sharpness, action.reload, action.stamina),
            (sharpness, rounds, stamina)
        );
        assert!(!action.evade_repair);
        s.stance(true);
        assert_eq!(s.observe(sheathed).actions, Actions::default());
        assert_eq!(s.fx.plays, [Fx::Hone]);
        let mut s = wearing("s968", 1);
        s.gear.weapon = weapon;
        let limit = if weapon == 13 { 50 } else { 20 };
        s.movement(&roll(), || limit);
        assert_eq!(s.tick(0.).actions, Actions::default());
        s.movement(&roll(), || limit - 1);
        let a = s.tick(0.).actions;
        assert_eq!(a.restore_sharpness, sharpness / 2);
        assert_eq!(a.reload, rounds / 2);
        assert_eq!(a.stamina, 0);
        assert_eq!(a.evade_repair, weapon != 17);
    }
}

#[test]
fn only_live_weapon_blast_and_completed_preparation_change_their_own_channels() {
    let h = target(1);
    let blast = Hit {
        phase: Phase::Blast,
        ..h
    };
    let mut s = wearing("s1052", 1);
    assert_eq!(s.query(h).blast_damage, 1.20);
    assert_eq!(s.query(h).blast_buildup, 0.);
    s.query(blast);
    assert_eq!(s.fx.hits, [(Fx::Blast, h.position)]);
    for tier in 1..=2 {
        let mut s = wearing("s639", tier);
        let time = if tier == 1 { 1800. } else { 2700. };
        s.observe(Sample {
            preparation: 1,
            ..sample()
        });
        s.tick(time - 1.);
        assert_eq!(
            s.query(h).blast_buildup,
            if tier == 1 { 1.25 } else { 1.40 }
        );
        assert_eq!(s.query(h).blast_damage, 0.);
        s.query(blast);
        s.tick(1.);
        assert_eq!(s.query(h).blast_buildup, 0.);
        assert_eq!(s.query(h).physical_pct, if tier == 1 { 0 } else { 110 });
        assert_eq!(s.query(target(2)).physical_pct, 0);
        s.tick(479.);
        assert_eq!(s.query(h).physical_pct, 0);
        let mut q = wearing("s637", tier);
        let head = Hit {
            stun_head: true,
            angry: true,
            ..h
        };
        assert_eq!(q.query(h).stun_add, 0);
        assert_eq!(q.query(head).stun_add, if tier == 1 { 20 } else { 30 });
        q.land(head);
        assert_eq!(q.query(head).stun_add, 0);
        q.tick(60.);
        assert_eq!(
            q.query(Hit {
                angry: false,
                ..head
            })
            .stun_add,
            if tier == 1 { 10 } else { 15 }
        );
    }
}

#[test]
fn cinder_burns_refresh_and_expire_per_spawn() {
    let mut s = wearing("s639", 2);
    s.observe(Sample {
        preparation: 1,
        ..sample()
    });
    for h in [target(1), target(2), target(1)] {
        s.query(Hit {
            phase: Phase::Blast,
            ..h
        });
        s.tick(60.);
    }
    assert_eq!(s.burns.len(), 2);
    s.tick(300.);
    assert_eq!(s.query(target(1)).physical_pct, 110);
    assert_eq!(s.query(target(2)).physical_pct, 110);
    s.tick(60.);
    assert_eq!(s.query(target(2)).physical_pct, 0);
    assert_eq!(s.query(target(1)).physical_pct, 110);
    s.tick(60.);
    assert!(s.burns.is_empty());
}

#[test]
fn shield_blocks_one_direct_hit_and_sheathing_does_not_reset_it() {
    for tier in 1..=2 {
        let mut s = wearing("s621", tier);
        let incoming = Incoming {
            damage: 60,
            large: true,
            ..Default::default()
        };
        let mut hit = incoming;
        s.incoming(&mut hit);
        assert_eq!(hit.cut, 0);
        s.stance(true);
        s.incoming(&mut hit);
        assert_eq!(hit.cut, if tier == 1 { 35 } else { 50 });
        assert_eq!(
            hit.ignore,
            defense::FLINCH | defense::TRIP | if tier == 2 { defense::LAUNCH } else { 0 }
        );
        s.stance(false);
        s.stance(true);
        let mut second = incoming;
        s.incoming(&mut second);
        assert_eq!(second.cut, 0);
        s.tick(if tier == 1 { 720. } else { 480. });
        s.incoming(&mut second);
        assert_eq!(hit, second);
    }
    let mut s = wearing("s938", 1);
    for damage in [0, 1, 5, 6] {
        let mut hit = Incoming {
            damage,
            ..Default::default()
        };
        s.incoming(&mut hit);
        assert_eq!(hit.cut, if matches!(damage, 1 | 5) { 100 } else { 0 });
    }
}

#[test]
fn wind_only_affects_drawn_movement_and_bubbles_use_the_action_threshold() {
    let mut s = wearing("s996", 1);
    for art in [Art::Started, Art::AutoSheatheEnded] {
        assert_eq!(
            s.movement(
                &movement::Sample {
                    art,
                    drawn: true,
                    ..Default::default()
                },
                || 0
            )
            .drawn_speed,
            15
        );
        assert_eq!(s.immunity(), defense::WIND);
        s.stance(false);
        assert_eq!(s.immunity(), 0);
    }
    for (evade, n) in [(Evade::Step, 4), (Evade::Roll, 3)] {
        let mut s = wearing("s924", 1);
        let m = movement::Sample { evade, ..roll() };
        for _ in 1..n {
            assert_eq!(s.movement(&m, || 0).evade_frames, 0);
            s.tick(300.);
        }
        let b = s.movement(&m, || 0);
        assert_eq!((b.evade_frames, b.fixed_cost_cut), (6, 30));
        s.reaction(defense::ROAR);
        assert_eq!(s.bubbles, 0.);
        s.movement(&m, || 0);
        s.tick(301.);
        s.movement(&m, || 0);
        assert_eq!(s.bubble_hits, 1);
    }
}

#[test]
fn sustained_bonuses_clear_on_their_own_break_conditions() {
    let mut s = wearing("s1060", 1);
    assert_eq!(s.tick(1799.).stamina_reduction, 0);
    let out = s.tick(1.);
    assert_eq!(out.stamina_reduction, 30);
    assert_eq!(out.skills, [85, 139]);
    s.damaged();
    assert_eq!(s.tick(0.).skills, [0, 0]);
    assert_eq!(s.fx.plays, [Fx::Tempest]);
    let mut s = wearing("s1118", 2);
    s.tick(1200.);
    s.observe(Sample {
        engaged: false,
        elapsed: 599.,
        ..sample()
    });
    s.tick(2400.);
    assert_eq!(s.immunity(), defense::ROAR);
    assert_eq!(s.query(target(1)).physical_pct, 112);
    s.observe(Sample {
        engaged: false,
        elapsed: 600.,
        ..sample()
    });
    assert_eq!(s.immunity(), 0);
    let mut s = wearing("s1116", 2);
    let stand = movement::Sample {
        drawn: true,
        elapsed: 120.,
        ..Default::default()
    };
    s.movement(&stand, || 0);
    let mut incoming = Incoming {
        damage: 35,
        ..Default::default()
    };
    s.incoming(&mut incoming);
    assert_eq!(incoming.cut, 25);
    assert_eq!(incoming.ignore, defense::FLINCH | defense::TRIP);
    assert_eq!(s.query(target(1)).physical_pct, 108);
    s.reaction(defense::LAUNCH);
    assert_eq!(s.query(target(1)).physical_pct, 0);
    s.movement(&stand, || 0);
    s.movement(
        &movement::Sample {
            launched: true,
            ..stand
        },
        || 0,
    );
    assert_eq!(s.steady, 0.);
    s.movement(&stand, || 0);
    s.movement(
        &movement::Sample {
            moving: true,
            ..stand
        },
        || 0,
    );
    assert_eq!(s.steady, 0.);
}

#[test]
fn changing_or_losing_armor_discards_timers_and_queued_recovery() {
    let mut s = wearing("s635", 2);
    assert_eq!(s.triggers(), (35, false));
    s.movement(
        &movement::Sample {
            stamina_spent: 120.,
            engaged: true,
            ..roll()
        },
        || 0,
    );
    assert_eq!(s.triggers(), (35, true));
    s.clear();
    assert_eq!(s.triggers(), (35, false));
    assert_eq!(wearing("s1074", 1).triggers(), (45, false));
    let mut black = wearing("s1253", 1);
    assert!(
        black
            .observe(Sample {
                spawned: true,
                reset: true,
                ..sample()
            })
            .actions
            .refill
    );
    assert!(
        !black
            .observe(Sample {
                reset: true,
                ..sample()
            })
            .actions
            .refill
    );
    let mut s = wearing("s619", 1);
    s.movement(&roll(), || 0);
    s.land(target(1));
    s.clear();
    assert!(s.fx.hits.is_empty() && s.fx.plays.is_empty());
    assert_eq!(s.tick(0.).actions, Actions::default());
    assert_eq!(s.query(target(1)).physical_pct, 0);
}
