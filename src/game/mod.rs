mod door;
mod firefly;
mod player;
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
    ctx.spawn("player")
        .with_position(Vec3::new(0.0, 2.0, 0.0))
        .with_behaviour(Player::new());
    ctx.spawn("firefly_creator")
        .with_behaviour(firefly::FireflyCreator::new(
            Vec3::new(0., 2.0, 0.0),
            10.0,
            5.0,
        ));
    Ok(())
}
