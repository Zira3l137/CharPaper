use std::collections::BTreeMap;

use crate::error::SuiteError;
use crate::manifest::Aim;
use crate::manifest::ClipMode;
use crate::manifest::FacesCamera;
use crate::manifest::Hotspot;
use crate::manifest::Manifest;
use crate::manifest::Physics;
use crate::manifest::SCHEMA_VERSION;
use crate::manifest::Trigger;
use crate::manifest::Wind;

use super::{ClipFile, Environment, ExpressionFile};

pub(super) fn check_header(manifest: &Manifest) -> Result<(), SuiteError> {
    if manifest.schema != SCHEMA_VERSION {
        return Err(SuiteError::Schema { found: manifest.schema, supported: SCHEMA_VERSION });
    }
    let timeline = manifest.timeline;
    if !(timeline.fps.is_finite() && timeline.fps > 0.0 && timeline.end >= timeline.start) {
        return Err(SuiteError::Timeline(timeline));
    }
    Ok(())
}

// Bones are looked up on the armature as it loads; what's checked here is what no armature
// could make right.
pub(super) fn check_physics(physics: &Physics) -> Result<(), SuiteError> {
    let mut taken = BTreeMap::new();
    for (name, chain) in &physics.chains {
        let fail = |problem: String| SuiteError::Physics { name: name.clone(), problem };
        if chain.bones.is_empty() {
            return Err(fail("has no bones".into()));
        }
        // Two chains on one bone would each turn it their own way.
        for bone in &chain.bones {
            if let Some(other) = taken.insert(bone, name) {
                return Err(fail(format!("shares the bone {bone:?} with {other:?}")));
            }
        }
        let fraction = |value: Option<f32>| value.is_some_and(|v| !(0.0..=1.0).contains(&v));
        if fraction(chain.stiffness) || fraction(chain.drag) {
            return Err(fail("`stiffness` and `drag` go from 0 to 1".into()));
        }
        let negative = |value: f32| !(value.is_finite() && value >= 0.0);
        let sizes = [Some(chain.length), chain.radius, chain.gravity];
        if sizes.into_iter().flatten().any(negative) {
            return Err(fail("`length`, `radius` and `gravity` can't be negative".into()));
        }
    }
    for (name, collider) in &physics.colliders {
        if !(collider.length >= 0.0 && collider.radius > 0.0 && collider.length.is_finite()) {
            let problem = "needs a `radius` above 0, and a `length` of 0 or more".into();
            return Err(SuiteError::Physics { name: name.clone(), problem });
        }
    }
    Ok(())
}

// Each entry has to make sense on its own; the object or bone is looked up as it loads. The
// axes clashing would make Blender refuse the constraint too.
pub(super) fn check_facing(entries: &[FacesCamera]) -> Result<(), SuiteError> {
    for entry in entries {
        let owner = match (&entry.object, &entry.bone, &entry.armature) {
            (Some(object), None, None) => format!("object {object:?}"),
            (None, Some(bone), Some(armature)) => format!("bone {bone:?} of {armature:?}"),
            _ => {
                let problem = "needs an `object`, or a `bone` and its `armature`".into();
                return Err(SuiteError::FacesCamera { owner: "an entry".into(), problem });
            }
        };
        let fail = |problem: &str| SuiteError::FacesCamera {
            owner: owner.clone(),
            problem: problem.to_string(),
        };
        let track = entry.track.line();
        match entry.constraint {
            Aim::DampedTrack if entry.lock.is_some() || entry.up.is_some() => {
                return Err(fail("`damped_track` takes no `lock` or `up`"));
            }
            Aim::LockedTrack => match entry.lock {
                None => return Err(fail("`locked_track` needs a `lock` axis")),
                Some(lock) if lock.line() == track => {
                    return Err(fail("`track` and `lock` are on one line"));
                }
                Some(_) if entry.up.is_some() => return Err(fail("`locked_track` takes no `up`")),
                Some(_) => {}
            },
            Aim::TrackTo => match entry.up {
                None => return Err(fail("`track_to` needs an `up` axis")),
                Some(up) if up.line() == track => {
                    return Err(fail("`track` and `up` are on one line"));
                }
                Some(_) if entry.lock.is_some() => return Err(fail("`track_to` takes no `lock`")),
                Some(_) => {}
            },
            _ => {}
        }
        if entry.target_z.is_some() && entry.constraint != Aim::TrackTo {
            return Err(fail("only `track_to` takes `target_z`"));
        }
        if entry.influence.is_some_and(|i| !(0.0..=1.0).contains(&i)) {
            return Err(fail("`influence` goes from 0 to 1"));
        }
    }
    Ok(())
}

// Clips and expressions that aren't there are refused, as for settings: the add-on writes
// them, so one that doesn't match is a suite out of date. An actor only has to be in one
// environment. An area's armature isn't checked: any armature of an environment can carry
// one, clips or not, and only its file knows which it has.
pub(super) fn check_hotspot(
    hotspot: &Hotspot,
    clips: &[ClipFile],
    expressions: &[ExpressionFile],
    environments: &[Environment],
) -> Result<(), String> {
    for area in &hotspot.areas {
        let finite = area.length.is_finite() && area.radius.is_finite();
        if !finite || area.length < 0.0 || area.radius <= 0.0 {
            return Err(format!(
                "bone {:?} needs a length of 0 or more and a radius above 0",
                area.bone
            ));
        }
    }
    let find = |actor: &Option<String>, clip: &str| -> Result<&ClipFile, String> {
        let found = match actor {
            None => clips.iter().find(|c| c.name == clip),
            Some(name) => {
                let named = environments.iter().flat_map(|e| &e.actors).filter(|a| &a.name == name);
                named.flat_map(|a| &a.clips).find(|c| c.name == clip)
            }
        };
        let owner = actor.as_deref().unwrap_or("the character");
        found.ok_or_else(|| format!("{owner} has no clip {clip:?}"))
    };
    let pointed = matches!(hotspot.trigger, Trigger::Click | Trigger::Hover);
    if !pointed && !hotspot.areas.is_empty() {
        return Err("only `click` and `hover` hotspots have `areas`".into());
    }
    if pointed && hotspot.after.is_some() {
        return Err("only `idle` and `welcome` hotspots have `after`".into());
    }
    if hotspot.after.is_some_and(|after| !(after.is_finite() && after > 0.0)) {
        return Err("`after` must be more than 0 seconds".into());
    }
    for wanted in &hotspot.clips {
        find(&wanted.actor, &wanted.clip)?;
        if wanted.from == Some(0) {
            return Err(format!("clip {:?}: `from` counts from 1", wanted.clip));
        }
    }
    for wanted in &hotspot.during {
        find(&wanted.actor, &wanted.clip)?;
    }
    if hotspot.trigger == Trigger::Welcome && !hotspot.meanwhile.is_empty() {
        return Err("a `welcome` hotspot isn't held, so it has no `while`".into());
    }
    for (field, list) in [("while", &hotspot.meanwhile), ("then", &hotspot.then)] {
        for (at, wanted) in list.iter().enumerate() {
            let clip = find(&wanted.actor, &wanted.clip)?;
            // What the character plays on and on after is the viewer's pick, so it must be one.
            let hidden = field == "then" && wanted.actor.is_none() && clip.reaction_only;
            if clip.mode == ClipMode::Once || hidden {
                return Err(format!(
                    "`{field}` names {:?}, which doesn't play on and on: it has to be a timeline \
                     or hold clip{}",
                    wanted.clip,
                    if field == "then" { ", and not only for hotspots" } else { "" }
                ));
            }
            if list[..at].iter().any(|other| other.actor == wanted.actor) {
                let owner = wanted.actor.as_deref().unwrap_or("the character");
                return Err(format!("`{field}` names two clips for {owner}"));
            }
        }
    }
    if let Some(name) = &hotspot.expression
        && !expressions.iter().any(|e| &e.name == name)
    {
        return Err(format!("the character has no expression {name:?}"));
    }
    if hotspot.cooldown.is_some_and(|c| !(c.is_finite() && c >= 0.0)) {
        return Err("`cooldown` must be 0 or more seconds".into());
    }
    Ok(())
}

pub(super) fn check_wind(wind: &Wind) -> Result<(), String> {
    let direction = wind.direction;
    if !direction.iter().all(|v| v.is_finite()) || direction.iter().all(|v| *v == 0.0) {
        return Err("needs a `direction` that points somewhere".into());
    }
    if !(wind.strength.is_finite() && wind.strength >= 0.0) {
        return Err("can't have a negative `strength`".into());
    }
    if wind.gusts.is_some_and(|gusts| !(0.0..=1.0).contains(&gusts)) {
        return Err("`gusts` go from 0 to 1".into());
    }
    Ok(())
}
