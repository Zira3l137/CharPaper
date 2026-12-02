use std::time::Duration;

use bevy::prelude::*;
use charpaper_settings::Volumes;
use rodio::Player;

use crate::AudioSource;
use crate::FadeOut;
use crate::Fader;
use crate::Pause;
use crate::Sound;
use crate::SoundFailed;
use crate::envelope::Envelope;
use crate::layer_volume;
use crate::master_volume;
use crate::output::Output;

// A sound that is playing.
#[derive(Component)]
pub(crate) struct Voice {
    player: Player,
    envelope: Envelope,
    // Follows the Fader of the entity the sound hangs under, if it has one.
    group: Envelope,
    // See Output::generation.
    generation: u32,
    // Where in the file the player began. A player counts its position from there.
    offset: Duration,
}

// Waits while there is no device, so a sound asked for meanwhile starts once one is back.
#[expect(
    clippy::type_complexity,
    reason = "the voice queue query excludes sounds already playing or fading out"
)]
pub(crate) fn start_sounds(
    mut commands: Commands,
    output: Res<Output>,
    assets: Res<AssetServer>,
    sources: Res<Assets<AudioSource>>,
    volumes: Res<Volumes>,
    queued: Query<(Entity, &Sound, Option<&ChildOf>), (Without<Voice>, Without<FadeOut>)>,
    faders: Query<&Fader>,
) {
    let Some(device) = output.device() else {
        return;
    };
    for (entity, sound, parent) in &queued {
        let Some(source) = sources.get(&sound.source) else {
            // The asset server has said why already.
            if assets.load_state(sound.source.id()).is_failed() {
                fail(&mut commands, entity);
            }
            continue;
        };
        let envelope = Envelope::fading_in(sound.fade_in);
        let fader = parent.and_then(|parent| faders.get(parent.parent()).ok());
        let group = Envelope::new(fader.map_or(1.0, |fader| fader.level));
        match device.play(source.clone(), sound.looped, Duration::ZERO, (&envelope, &group)) {
            Ok(player) => {
                player.set_volume(layer_volume(&volumes, sound.layer));
                commands.entity(entity).insert(Voice {
                    player,
                    envelope,
                    group,
                    generation: output.generation,
                    offset: Duration::ZERO,
                });
            }
            Err(err) => {
                warn!("cannot play {}: {err}", describe(sound));
                fail(&mut commands, entity);
            }
        }
    }
}

// A loop starts over; anything else picks up where it was.
pub(crate) fn move_to_new_device(
    mut commands: Commands,
    output: Res<Output>,
    sources: Res<Assets<AudioSource>>,
    volumes: Res<Volumes>,
    mut voices: Query<(Entity, &Sound, &mut Voice)>,
) {
    let Some(device) = output.device() else {
        return;
    };
    for (entity, sound, mut voice) in &mut voices {
        if voice.generation == output.generation {
            continue;
        }
        let from = match sound.looped {
            true => Duration::ZERO,
            false => voice.offset + voice.player.get_pos(),
        };
        let played = sources.get(&sound.source).map(|source| {
            let envelopes = (&voice.envelope, &voice.group);
            device.play(source.clone(), sound.looped, from, envelopes)
        });
        match played {
            Some(Ok(player)) => {
                player.set_volume(layer_volume(&volumes, sound.layer));
                voice.player = player;
                voice.generation = output.generation;
                voice.offset = from;
            }
            _ => fail(&mut commands, entity),
        }
    }
}

pub(crate) fn apply_volumes(
    volumes: Res<Volumes>,
    output: Res<Output>,
    voices: Query<(&Sound, &Voice)>,
) {
    if let Some(device) = output.device() {
        device.master.set_volume(master_volume(&volumes));
    }
    for (sound, voice) in &voices {
        voice.player.set_volume(layer_volume(&volumes, sound.layer));
    }
}

pub(crate) fn follow_faders(
    faders: Query<(Entity, &Fader), Changed<Fader>>,
    voices: Query<(&Voice, &ChildOf)>,
) {
    for (group, fader) in &faders {
        for (voice, _) in voices.iter().filter(|(_, parent)| parent.parent() == group) {
            voice.group.fade_to(fader.level, fader.over);
        }
    }
}

pub(crate) fn fade_out(
    mut commands: Commands,
    fading: Query<(Entity, Ref<FadeOut>, Option<&Voice>)>,
) {
    for (entity, fade, voice) in &fading {
        match voice {
            None => commands.entity(entity).despawn(),
            Some(voice) if fade.is_added() => voice.envelope.fade_to(0.0, fade.0),
            Some(voice) if voice.envelope.level() == 0.0 => commands.entity(entity).despawn(),
            Some(_) => {}
        }
    }
}

const PAUSE_FADE: Duration = Duration::from_millis(400);

pub(crate) fn follow_pauses(voices: Query<(&Voice, Has<Pause>), Without<FadeOut>>) {
    for (voice, paused) in voices {
        if paused {
            voice.envelope.fade_to(0.0, PAUSE_FADE);
            if voice.envelope.level() == 0.0 && !voice.player.is_paused() {
                voice.player.pause();
            }
        } else if voice.player.is_paused() {
            voice.player.play();
            voice.envelope.fade_to(1.0, PAUSE_FADE);
        }
    }
}

pub(crate) fn despawn_finished(
    mut commands: Commands,
    voices: Query<(Entity, &Sound, &Voice), Without<FadeOut>>,
) {
    for (entity, sound, voice) in &voices {
        if !sound.looped && voice.player.empty() {
            commands.entity(entity).despawn();
        }
    }
}

fn fail(commands: &mut Commands, entity: Entity) {
    commands.trigger(SoundFailed { entity });
    commands.entity(entity).despawn();
}

fn describe(sound: &Sound) -> String {
    match sound.source.path() {
        Some(path) => path.to_string(),
        None => "a sound".to_string(),
    }
}
