mod door;
mod firefly;
mod player;
mod round;
mod slenderman;

use crate::{engine::prelude::*, game::door::Door};
use player::Player;

pub fn setup(ctx: &mut Context) -> anyhow::Result<()> {
    ctx.load_level("levels/level.toml")?;
    if let Some(ground) = ctx.find("ground") {
        ctx.set_grass_ground(ground, "model_ground", Some("textures/grass_mask.png"))?;
    }

    for id in ctx.find_all("door") {
        ctx.add_behaviour(id, Door::new(90.0));
    }
    let player = ctx
        .spawn("player")
        .with_position(Vec3::new(0.0, 2.0, 0.0))
        .with_behaviour(Player::new())
        .id();
    let floor = ctx.ground_height(Vec2::new(0., 6.)).unwrap_or(0.);
    let threat = ctx.spawn_prefab(
        "slenderman",
        Transform::from_position(Vec3::new(0., floor + 0.006, 6.)),
    )?;
    ctx.set_visibility(threat, Visibility::Hidden);
    let controller = round::Controller::new(ctx, player)?;
    // Both run in late_update, in insertion order: collection resolves before attacks.
    ctx.add_behaviour(threat, controller);
    ctx.add_behaviour(threat, slenderman::Slenderman::default());
    ctx.set_controller(threat);
    ctx.pause_simulation(true);
    *ctx.overlay() = round::Controller::menu_overlay();
    ctx.spawn("firefly_creator")
        .with_behaviour(firefly::FireflyCreator::new(
            Vec3::new(0., 2.0, 0.0),
            10.0,
            5.0,
        ));
    Ok(())
}
