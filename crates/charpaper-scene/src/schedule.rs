use bevy::app::AnimationSystems;
use bevy::prelude::*;
use bevy::transform::TransformSystems;

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum SceneSet {
    Switch,
    Fill,
    Run,
}

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum PoseSet {
    Clock,
    Mix,
    Aim,
    Face,
    Physics,
    Correctives,
}

pub(crate) fn configure(app: &mut App) {
    app.configure_sets(Update, (SceneSet::Switch, SceneSet::Fill, SceneSet::Run).chain())
        .configure_sets(
            PostUpdate,
            (
                PoseSet::Clock,
                PoseSet::Mix,
                AnimationSystems,
                PoseSet::Aim,
                PoseSet::Face,
                PoseSet::Physics,
                TransformSystems::Propagate,
                PoseSet::Correctives,
            )
                .chain(),
        );
}

#[cfg(test)]
mod tests {
    use bevy::transform::TransformPlugin;

    use super::*;

    #[test]
    fn scene_sets_apply_deferred_changes_between_phases() {
        #[derive(Component)]
        struct Active;

        #[derive(Component)]
        struct Filled;

        let mut app = App::new();
        configure(&mut app);
        app.add_systems(
            Update,
            (
                (|filled: Query<(), With<Filled>>| assert_eq!(filled.iter().count(), 1))
                    .in_set(SceneSet::Run),
                (|mut commands: Commands, active: Query<Entity, With<Active>>| {
                    commands.entity(active.single().unwrap()).insert(Filled);
                })
                .in_set(SceneSet::Fill),
                (|mut commands: Commands| {
                    commands.spawn(Active);
                })
                .in_set(SceneSet::Switch),
            ),
        );
        app.update();
    }

    #[test]
    fn pose_sets_keep_current_frame_order_with_or_without_bevy_animation() {
        #[derive(Resource, Default)]
        struct Trace(Vec<&'static str>);

        #[derive(Component)]
        struct Joint;

        #[derive(Component)]
        struct Cue;

        for with_bevy_animation in [true, false] {
            let mut app = App::new();
            configure(&mut app);
            app.add_plugins(TransformPlugin).init_resource::<Trace>();
            let root = app.world_mut().spawn(Transform::from_xyz(10.0, 0.0, 0.0)).id();
            app.world_mut().spawn((Joint, Transform::default(), ChildOf(root)));
            app.add_systems(
                PostUpdate,
                (
                    (|mut trace: ResMut<Trace>, joints: Query<&GlobalTransform, With<Joint>>| {
                        assert_eq!(joints.single().unwrap().translation(), Vec3::X * 11.0);
                        trace.0.push("correctives");
                    })
                    .in_set(PoseSet::Correctives),
                    (|mut trace: ResMut<Trace>, mut joints: Query<&mut Transform, With<Joint>>| {
                        joints.single_mut().unwrap().translation.x = 1.0;
                        trace.0.push("physics");
                    })
                    .in_set(PoseSet::Physics),
                    (|mut trace: ResMut<Trace>| trace.0.push("face")).in_set(PoseSet::Face),
                    (|mut trace: ResMut<Trace>, cues: Query<(), With<Cue>>| {
                        assert_eq!(cues.iter().count(), 1);
                        trace.0.push("aim");
                    })
                    .in_set(PoseSet::Aim),
                    (|mut trace: ResMut<Trace>, mut commands: Commands| {
                        trace.0.push("mix");
                        commands.spawn(Cue);
                    })
                    .in_set(PoseSet::Mix),
                    (|mut trace: ResMut<Trace>| trace.0.push("clock")).in_set(PoseSet::Clock),
                ),
            );
            let mut expected = vec!["clock", "mix", "aim", "face", "physics", "correctives"];
            if with_bevy_animation {
                app.add_systems(
                    PostUpdate,
                    (|mut trace: ResMut<Trace>, cues: Query<(), With<Cue>>| {
                        assert_eq!(cues.iter().count(), 1);
                        trace.0.push("bevy animation");
                    })
                    .in_set(AnimationSystems),
                );
                expected.insert(2, "bevy animation");
            }
            app.update();
            assert_eq!(app.world().resource::<Trace>().0, expected);
        }
    }
}
