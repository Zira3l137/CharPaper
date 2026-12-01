use bevy::prelude::Transform;

pub(crate) fn to_anim(transform: &Transform) -> charpaper_anim::Transform {
    charpaper_anim::Transform {
        translation: transform.translation,
        rotation: transform.rotation,
        scale: transform.scale,
    }
}

pub(crate) fn to_bevy(transform: &charpaper_anim::Transform) -> Transform {
    Transform {
        translation: transform.translation,
        rotation: transform.rotation,
        scale: transform.scale,
    }
}
