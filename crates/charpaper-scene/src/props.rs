// Everything that moves besides the character: an environment's animated objects and
// armatures, and a moving camera. Each is mixed like the character, on its stage's timeline,
// so a prop keyed over the same frames as the character's clip moves in step with it.

use std::collections::BTreeMap;
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;

use bevy::prelude::*;
use charpaper_anim::Actor;
use charpaper_anim::ClipId;
use charpaper_anim::Event;
use charpaper_anim::Light;
use charpaper_anim::Mode;
use charpaper_audio::AudioSource;
use charpaper_audio::Hush;
use charpaper_audio::Layer;
use charpaper_audio::Sound;
use charpaper_suite::ClipCue;
use charpaper_suite::ClipFile;
use charpaper_suite::ClipMode;
use charpaper_suite::Suite;

use crate::actor::BoundActor;
use crate::assets::asset_path;
use crate::clips::ClipAsset;
use crate::clips::Timeline;
use crate::clips::due;
use crate::hotspots::Reactions;
use crate::schedule::PoseSet;
use crate::stage::StageOf;

pub(crate) struct PropsPlugin;

impl Plugin for PropsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PostUpdate, (add_loaded_clips, mix_props).chain().in_set(PoseSet::Mix));
    }
}

// A prop's own clip plays in the first slot; reactions play above it.
const BASE: usize = 0;
pub(crate) const REACTIONS: Reactions = Reactions { replacing: 1, layers: 2..5 };
const SLOTS: usize = 5;
const FADE: Duration = Duration::from_millis(250);

#[derive(Component)]
pub(crate) struct PropActor {
    name: String,
    bound: BoundActor,
    clips: Vec<PropClip>,
    sounds: BTreeMap<PathBuf, Handle<AudioSource>>,
    light: Option<LitBy>,
    started: bool,
    // The clip it plays by itself, as suite.toml picks it.
    own: Option<String>,
    base: Option<String>,
}

struct PropClip {
    name: String,
    file: Handle<ClipAsset>,
    mode: ClipMode,
    cues: Vec<ClipCue>,
    id: Option<ClipId>,
}

// The light the prop is, with the strength and linear color its file gave it, which its clips'
// light curves multiply.
struct LitBy {
    entity: Entity,
    strength: f32,
    color: LinearRgba,
    written: Light,
}

// A sound one of a stage's props played, as a child of that stage.
#[derive(Component)]
pub(crate) struct PropSound;

type Lights<'w, 's> = Query<
    'w,
    's,
    AnyOf<(&'static mut PointLight, &'static mut SpotLight, &'static mut DirectionalLight)>,
>;

// The rig is the prop's node and every named node under it, at rest as they spawned, except
// those of `others`, which are props of their own.
pub(crate) fn bind_prop(
    root: Entity,
    others: &HashSet<Entity>,
    children: &Query<&Children>,
    nodes: &Query<(&Name, &Transform)>,
) -> BoundActor {
    let mut pending = vec![root];
    let entities = std::iter::from_fn(|| {
        let node = pending.pop()?;
        let below = children.get(node).map(|c| &**c).unwrap_or_default();
        pending.extend(below.iter().filter(|child| !others.contains(child)));
        Some(node)
    });
    BoundActor::bind(entities, nodes, SLOTS, FADE)
}

impl PropActor {
    pub(crate) fn new(
        name: &str,
        bound: BoundActor,
        (clips, own): (&[ClipFile], Option<&str>),
        (suite, assets): (&Suite, &AssetServer),
        light: Option<(Entity, f32, Color)>,
    ) -> Self {
        let mut sounds = BTreeMap::new();
        for cue in clips.iter().flat_map(|clip| &clip.cues) {
            sounds
                .entry(cue.sound.clone())
                .or_insert_with(|| assets.load(asset_path(suite, &cue.sound)));
        }
        let clips = clips
            .iter()
            .map(|clip| PropClip {
                name: clip.name.clone(),
                file: assets.load(asset_path(suite, &clip.json)),
                mode: clip.mode,
                cues: clip.cues.clone(),
                id: None,
            })
            .collect();
        let light = light.map(|(entity, strength, color)| LitBy {
            entity,
            strength,
            color: color.to_linear(),
            written: Light::default(),
        });
        Self {
            name: name.to_string(),
            bound,
            clips,
            sounds,
            light,
            started: false,
            own: own.map(str::to_owned),
            base: None,
        }
    }
}

impl PropActor {
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn mixer(&self) -> &Actor {
        self.bound.mixer()
    }

    pub(crate) fn mixer_mut(&mut self) -> &mut Actor {
        self.bound.mixer_mut()
    }

    pub(crate) fn node(&self, name: &str) -> Option<Entity> {
        self.bound.node(name)
    }

    // None while it is still loading.
    pub(crate) fn clip_id(&self, name: &str) -> Option<ClipId> {
        self.clips.iter().find(|clip| clip.name == name)?.id
    }

    pub(crate) fn clip_mode(&self, name: &str) -> Option<ClipMode> {
        Some(self.clips.iter().find(|clip| clip.name == name)?.mode)
    }

    // The clip it plays on and on: its own, or the one a hotspot switched it to.
    pub(crate) fn base(&self) -> Option<&str> {
        self.base.as_deref()
    }

    // Plays a timeline or hold clip on and on from now, at once: a reaction fading out above
    // hides the switch. False until it has loaded.
    pub(crate) fn switch(&mut self, name: &str) -> bool {
        let Some(clip) = self.clips.iter().find(|clip| clip.name == name) else {
            return false;
        };
        let (Some(id), Some(mode)) = (clip.id, base_mode(clip.mode)) else {
            return false;
        };
        self.bound.mixer_mut().cut(BASE, id, mode);
        self.base = Some(name.to_string());
        self.started = true;
        true
    }
}

// The strength and color a light spawned with, on the node itself or the child glTF puts it on.
pub(crate) fn light_of(
    root: Entity,
    children: &Query<&Children>,
    lights: &Query<AnyOf<(&PointLight, &SpotLight, &DirectionalLight)>>,
) -> Option<(Entity, f32, Color)> {
    let below = children.get(root).map(|c| &**c).unwrap_or_default();
    std::iter::once(&root).chain(below).find_map(|&entity| match lights.get(entity).ok()? {
        (Some(point), _, _) => Some((entity, point.intensity, point.color)),
        (_, Some(spot), _) => Some((entity, spot.intensity, spot.color)),
        (_, _, Some(sun)) => Some((entity, sun.illuminance, sun.color)),
        (None, None, None) => None,
    })
}

pub(crate) fn base_mode(mode: ClipMode) -> Option<Mode> {
    match mode {
        ClipMode::Timeline => Some(Mode::Timeline),
        ClipMode::Hold => Some(Mode::Hold),
        ClipMode::Once => None,
    }
}

// A prop plays its first timeline clip from the moment that clip has loaded, or holds its
// first hold clip. Its Once clips wait to be played on it.
fn add_loaded_clips(mut props: Query<&mut PropActor>, files: Res<Assets<ClipAsset>>) {
    for mut prop in &mut props {
        let prop = &mut *prop;
        for clip in prop.clips.iter_mut().filter(|clip| clip.id.is_none()) {
            if let Some(file) = files.get(&clip.file) {
                clip.id = Some(prop.bound.mixer_mut().add_clip(file.0.clone()));
            }
        }
        if prop.started {
            continue;
        }
        let first = |mode: ClipMode| prop.clips.iter().find(|clip| clip.mode == mode);
        let picked = prop.own.as_ref().and_then(|own| prop.clips.iter().find(|c| &c.name == own));
        let picked = picked.filter(|clip| clip.mode != ClipMode::Once);
        let Some(own) =
            picked.or_else(|| first(ClipMode::Timeline)).or_else(|| first(ClipMode::Hold))
        else {
            prop.started = true;
            continue;
        };
        let Some(id) = own.id else {
            continue;
        };
        let mode = if own.mode == ClipMode::Hold { Mode::Hold } else { Mode::Timeline };
        prop.bound.mixer_mut().play(BASE, id, mode);
        prop.base = Some(own.name.clone());
        prop.started = true;
        debug!("prop {:?} plays its clip", prop.name);
    }
}

fn mix_props(
    mut commands: Commands,
    time: Res<Time>,
    hush: Res<Hush>,
    mut props: Query<(Entity, &mut PropActor)>,
    stage_of: StageOf,
    timelines: Query<&Timeline>,
    mut transforms: Query<&mut Transform>,
    mut lights: Lights,
) {
    for (entity, mut prop) in &mut props {
        let Some(stage) = stage_of.get(entity) else {
            continue;
        };
        let Ok(timeline) = timelines.get(stage) else {
            continue;
        };
        let prop = &mut *prop;
        prop.bound.advance(timeline.seconds, time.delta_secs());
        prop.bound.write_pose(&mut transforms);

        let light = prop.bound.mixer().pose().light;
        if let Some(lit) = &mut prop.light
            && lit.written != light
            && let Ok((point, spot, sun)) = lights.get_mut(lit.entity)
        {
            let strength = lit.strength * light.strength;
            let [r, g, b] = light.color.to_array();
            let base = lit.color;
            let color = Color::linear_rgba(base.red * r, base.green * g, base.blue * b, base.alpha);
            if let Some(mut point) = point {
                (point.intensity, point.color) = (strength, color);
            }
            if let Some(mut spot) = spot {
                (spot.intensity, spot.color) = (strength, color);
            }
            if let Some(mut sun) = sun {
                (sun.illuminance, sun.color) = (strength, color);
            }
            lit.written = light;
        }

        if hush.0 {
            continue;
        }
        for event in prop.bound.events() {
            let Event::Passed { clip, .. } = *event else {
                continue;
            };
            let Some(played) = prop.clips.iter().find(|c| c.id == Some(clip)) else {
                continue;
            };
            for cue in due(&played.cues, event) {
                let Some(source) = prop.sounds.get(&cue.sound) else {
                    continue;
                };
                commands.spawn((
                    PropSound,
                    ChildOf(stage),
                    Sound {
                        source: source.clone(),
                        layer: Layer::Character,
                        looped: false,
                        fade_in: Duration::ZERO,
                    },
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use charpaper_anim::{Clip, Interpolation, LightTracks, Track};

    use super::*;
    use crate::stage::Stage;

    #[test]
    fn prop_owns_its_nodes_and_dispatches_lights_and_cues() {
        let mut world = World::new();
        let mut time = Time::<()>::default();
        time.advance_by(Duration::from_millis(250));
        world.insert_resource(time);
        world.insert_resource(Hush(false));

        let stage = world.spawn((Stage, Timeline::default())).id();
        let root = world.spawn((Name::new("prop"), Transform::default(), ChildOf(stage))).id();
        let nested = world.spawn((Name::new("nested"), Transform::default(), ChildOf(root))).id();
        let mut bound = world
            .run_system_cached_with(
                |In((root, nested)): In<(Entity, Entity)>,
                 children: Query<&Children>,
                 nodes: Query<(&Name, &Transform)>| {
                    bind_prop(root, &HashSet::from([nested]), &children, &nodes)
                },
                (root, nested),
            )
            .unwrap();
        assert_eq!(bound.node("prop"), Some(root));
        assert_eq!(bound.node("nested"), None);
        let light = world.spawn(PointLight { intensity: 100.0, ..default() }).id();
        let sound = PathBuf::from("lamp.ogg");
        let id = bound.mixer_mut().add_clip(Arc::new(Clip {
            duration: 1.0,
            light: LightTracks {
                strength: Track::new(vec![0.0], vec![0.5], Interpolation::Linear),
                ..default()
            },
            ..default()
        }));
        bound.mixer_mut().play(BASE, id, Mode::Timeline);
        world.entity_mut(root).insert(PropActor {
            name: "prop".into(),
            bound,
            clips: vec![PropClip {
                name: "flash".into(),
                file: Handle::default(),
                mode: ClipMode::Timeline,
                cues: vec![ClipCue { at: 0.25, sound: sound.clone() }],
                id: Some(id),
            }],
            sounds: BTreeMap::from([(sound, Handle::default())]),
            light: Some(LitBy {
                entity: light,
                strength: 100.0,
                color: LinearRgba::WHITE,
                written: Light::default(),
            }),
            started: true,
            own: None,
            base: Some("flash".into()),
        });

        for seconds in [0.0, 0.5, 0.75] {
            world.get_mut::<Timeline>(stage).unwrap().seconds = seconds;
            world.run_system_cached(mix_props).unwrap();
        }
        assert_eq!(world.get::<PointLight>(light).unwrap().intensity, 50.0);
        let mut cues = world.query_filtered::<&ChildOf, With<PropSound>>();
        assert_eq!(cues.single(&world).unwrap().parent(), stage);
    }
}
