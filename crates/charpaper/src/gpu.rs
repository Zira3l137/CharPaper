use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;

use bevy::prelude::*;
use bevy::render::Render;
use bevy::render::RenderApp;
use bevy::render::renderer::RenderInstance;
use bevy::render::settings::Backends;
use bevy::render::settings::PowerPreference;
use bevy::tasks::block_on;
use charpaper_settings::GraphicsCard;
use charpaper_settings::GraphicsCards;
use wgpu::DeviceType;

pub fn power_preference(card: GraphicsCard) -> PowerPreference {
    match card {
        GraphicsCard::Fastest => PowerPreference::HighPerformance,
        GraphicsCard::PowerSaving => PowerPreference::LowPower,
    }
}

// Counts the graphics cards once, for the panel to offer a choice only where there is one.
// Only the render world holds the wgpu instance that can list them, so the count comes back
// through a number both worlds share.
pub struct GpuPlugin;

#[derive(Resource, Clone, Default)]
struct Counted(Arc<AtomicUsize>);

impl Plugin for GpuPlugin {
    fn build(&self, app: &mut App) {
        let counted = Counted::default();
        app.init_resource::<GraphicsCards>()
            .insert_resource(counted.clone())
            .add_systems(Update, take_count);
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app.insert_resource(counted).add_systems(Render, count_cards);
        }
    }
}

// DX12 and Vulkan each list every card, so a card is known by its vendor and device. A
// software renderer is no card.
fn count_cards(
    instance: Option<Res<RenderInstance>>,
    counted: Res<Counted>,
    mut done: Local<bool>,
) {
    let Some(instance) = instance.filter(|_| !*done) else {
        return;
    };
    *done = true;
    let adapters = block_on(instance.0.enumerate_adapters(Backends::all()));
    let mut cards: Vec<(u32, u32)> = adapters
        .iter()
        .map(|adapter| adapter.get_info())
        .filter(|info| info.device_type != DeviceType::Cpu)
        .map(|info| (info.vendor, info.device))
        .collect();
    cards.sort_unstable();
    cards.dedup();
    debug!("graphics cards: {}", cards.len());
    counted.0.store(cards.len().max(1), Ordering::Relaxed);
}

fn take_count(counted: Res<Counted>, mut cards: ResMut<GraphicsCards>) {
    let count = counted.0.load(Ordering::Relaxed);
    if count != 0 {
        cards.set_if_neq(GraphicsCards(count));
    }
}
