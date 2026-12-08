#!/usr/bin/env bun
import { resolve } from 'node:path';
import { readFileSync } from 'node:fs';
import { proof, completedWorldFrame, worldPixels } from "./.exact/checkout/game/proof.mjs";

const play = async (session) => {
  await session.clock('settle');
  return session.world('world');
};

if (import.meta.main) await proof(import.meta, async ({ open, check, out, host, pin, pinSave, say }) => {
  if (process.argv.includes('--screenshot-only')) {
    check('screenshot uses web', host === 'web');
    const shot = await open();
    const w = await play(shot);
    await w.run(250);
    await shot.screenshot(resolve(out, 'game.png'));
    await shot.close();
    return;
  }

  const first = await open();
  const world = await play(first);
  pin(0, await world.snapshot());
  await world.run(400);

  let shown;
  if (host !== 'linux') {
    const shot = await first.screenshot(resolve(out, 'game.png'));
    shown = worldPixels(readFileSync(resolve(out, 'game.png')), shot, await first.layout(), await first.tree());
    const frame = completedWorldFrame(shown, (await first.state()).world?.[0]);
    if (frame.fallback) say('NOTE the HUD covers the whole canvas: the frame fact rests on ready and the first-draw report');
    check('the GPU host presents a completed frame of the world', frame.ok, frame);
  }
  await world.save(resolve(out, 'checkpoint.world'));
  const checkpoint = await world.snapshot();
  await world.run(300);
  const continued = await world.snapshot();
  await world.save(resolve(out, 'continued.world'));
  pinSave('continuation', resolve(out, 'continued.world'));
  await first.close();

  const restored = await open({ fresh: true, world: resolve(out, 'checkpoint.world') });
  const loaded = await play(restored);
  check('a fresh process restores the save', JSON.stringify(await loaded.snapshot()) === JSON.stringify(checkpoint));
  await loaded.run(300);
  check('a fresh process continues identically', JSON.stringify(await loaded.snapshot()) === JSON.stringify(continued));
  await loaded.save(resolve(out, 'restored.world'));
  check('continuation saves are byte-identical', readFileSync(resolve(out, 'continued.world')).equals(readFileSync(resolve(out, 'restored.world'))));
  await restored.close();

  // Gladecraft interactive checks: tools, material sub-palette, and atmosphere switching.
  if (shown) check('the starter glade fills most of the canvas', shown.share > 0.3, shown);
  const s = await open();
  await s.clock('settle');
  const node = (tree, id) => tree.nodes.find((n) => n.props?.testId === id);
  const initial = await s.tree();
  check('world and tool dock mount on launch', !!node(initial, 'world') && !!node(initial, 'tool-dock'));
  check('starter telemetry shows cottages, arches, and trees', node(initial, 'hud-stats')?.props?.text === '3 builds · 3 arches · 29 trees');
  await s.tap('btn-time');
  await s.clock('+100');
  check('time button advances to Sunset', node(await s.tree(), 'time-label')?.props?.text === 'Sunset');
  await s.close();
});
