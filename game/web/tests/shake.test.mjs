import '../bun-pin.mjs';
import assert from 'node:assert/strict';
import { test } from 'bun:test';
import dice from '../../fixtures/dice/page.mjs';
import { chromium } from '../../../tools/browser/launch.mjs';
import { motion } from '../shake.mjs';
import { Steps } from './steps.mjs';
import { devicePage } from './device-harness.mjs';
import { deferred, turns } from './lifecycle-cases.mjs';

const page = (requestPermission, options) => devicePage({
  devices: false, keys: dice.keys, multiTouch: dice.multiTouch, now: () => 100,
  browser: { isSecureContext: true, DeviceMotionEvent: { requestPermission } }, ...options,
});
const sample = (win, timeStamp, x, y = 0, z = 0) =>
  win.dispatch('devicemotion', { timeStamp, accelerationIncludingGravity: { x, y, z } });
const pulse = ['Pressed', 'Released'].map(name => ({ name, 0: 'roll' }));
const inputs = p => p.sent.filter(m => m.type === 'input').map(m => m.kind);

async function checkShake(mutate) {
  const p = await page(undefined, { mutate });
  const { game, win, canvas, doc } = p;
  try {
    p.clear();
    const enabling = game.shake(true);
    for (let i = 0; i < 360; i++) sample(win, 100 + 50 * i, 9.81 * Math.sin(i / 57), 0, 9.81 * Math.cos(i / 57));
    assert.equal(await enabling, 'enabled');
    assert.deepEqual(p.sent, [], 'slow turns never wake the worker');
    const shake = t => [20, -20, 21, -21, 20, -20].forEach((x, i) => sample(win, t + i * 50, x));
    shake(20000);
    assert.deepEqual(inputs(p), pulse, 'one shake yields one pulse');
    shake(21200);
    assert.deepEqual(inputs(p), [...pulse, ...pulse]);
    p.clear();
    canvas.dispatch('keydown', { code: 'Space' });
    shake(23000);
    canvas.dispatch('keyup', { code: 'Space' });
    assert.deepEqual(inputs(p), pulse, 'a held action stays down');
    p.clear();
    sample(win, 24000, 24);
    win.dispatch('blur');
    shake(25000);
    win.dispatch('focus');
    sample(win, 24080, -22);
    doc.hidden = true;
    doc.dispatch('visibilitychange');
    shake(26100);
    doc.hidden = false;
    doc.dispatch('visibilitychange');
    await game.suspend(true);
    shake(27200);
    await game.suspend(false);
    assert.deepEqual(inputs(p), [], 'each loss retires even a half shake');
    shake(28400);
    assert.deepEqual(inputs(p), pulse);
    assert.equal(await game.shake(false), 'disabled');
    shake(29600);
    assert.deepEqual(inputs(p), pulse);
    game.triggerShake();
    assert.deepEqual(inputs(p), [...pulse, ...pulse], 'button still works');
  } finally { await game.close(); }
}

test('the focused game alone receives a press for each shake', () => checkShake());
test('a late permission reply cannot start a listener after the owner leaves', async () => {
  for (const end of [p => p.game.shake(false), p => p.game.suspend(true), p => p.win.dispatch('blur'), p => p.game.close()]) {
    const grant = deferred();
    let asked = 0;
    const p = await page(() => { asked++; return grant.promise; });
    try {
      const enabling = p.game.shake(true);
      assert.equal(asked, 1);
      await end(p);
      grant.resolve('granted');
      await turns();
      sample(p.win, 200, 22);
      sample(p.win, 260, -22);
      assert.equal(await enabling, 'inactive');
      assert.deepEqual(inputs(p), []);
    } finally { await p.game.close(); }
  }
});

test('the button works without a grant, sensor or secure origin', async () => {
  for (const [browser, status, blocked] of [
    [{ isSecureContext: true, DeviceMotionEvent: { requestPermission: async () => 'denied' } }, 'denied'],
    [{ isSecureContext: true, DeviceMotionEvent: {} }, 'denied', 'gyroscope'],
    [{ isSecureContext: true, DeviceMotionEvent: {} }, 'denied', 'accelerometer'],
    [{ isSecureContext: true }, 'unavailable'], [{ isSecureContext: false, DeviceMotionEvent: {} }, 'unavailable'],
  ]) {
    const p = await page(undefined, { browser });
    if (blocked) p.doc.featurePolicy = { allowsFeature: name => name !== blocked };
    try {
      assert.equal(await p.game.shake(true), status);
      p.game.triggerShake();
      assert.deepEqual(inputs(p), pulse);
    } finally { await p.game.close(); }
  }
});

test('a page with no binding ships no motion listener or controls', async () => {
  const p = await page(undefined, { keys: {}, mutate: source => {
    assert.doesNotMatch(source, /devicemotion|requestPermission|triggerShake/);
    return source;
  } });
  await p.game.close();
});

test('seeded: counting every reversal in a shake rolls too often', async () => {
  await assert.rejects(checkShake(code => code.replace('if (t < quiet)', 'if (false)')), /one shake yields one pulse/);
});

test('stale permission and samples cannot enter a later listener', async () => {
  const first = deferred(), second = deferred(), grants = [first, second];
  const p = await page(() => grants.shift().promise);
  try {
    const a = p.game.shake(true), b = p.game.shake(true);
    first.resolve('granted');
    await turns();
    sample(p.win, 300, 21);
    sample(p.win, 360, -21);
    assert.equal(await a, 'inactive');
    second.resolve('granted');
    await turns();
    for (const [t, x] of [[10, 22], [75, -22], [400, null], [450, Infinity], [500, 0]]) sample(p.win, t, x);
    assert.equal(await b, 'enabled');
    assert.deepEqual(inputs(p), []);
    const motion = (timeStamp, y) => p.win.dispatch('devicemotion', { timeStamp, acceleration: { x: 0, y, z: 0 } });
    motion(600, -20);
    motion(950, 23);
    assert.deepEqual(inputs(p), [], 'unrelated bumps');
    motion(1020, -20);
    assert.deepEqual(inputs(p), pulse);
    await p.game.close();
    motion(2000, 20);
    motion(2050, -20);
    assert.deepEqual(inputs(p), pulse);
  } finally { await p.game.close(); }
});

test('a vertical shake rolls twice in two bursts with only gravity-inclusive readings', async () => {
  const p = await page();
  try {
    for (const sign of [1, -1]) for (const force of [16, 19, 22]) {
      p.clear();
      const ready = p.game.shake(true);
      for (let i = 0; i < 135; i++) {
        const bump = i % 70 < 5 || i % 70 >= 35 ? 0 : (i % 10 < 5 ? force : -force);
        sample(p.win, 100 + i * 20, 0, 0, sign * 9.81 + bump);
      }
      assert.equal(await ready, 'enabled');
      assert.deepEqual(inputs(p), [...pulse, ...pulse], 'gravity must not hide the return stroke');
    }
  } finally { await p.game.close(); }
});

test('a second tap cancels a pending Shake request without asking twice', async () => {
  const steps = new Steps();
  const result = await steps.owner.run(async () => {
    const browser = await steps.launch(chromium().executable, 'shake-toggle');
    const page = await browser.newPage({ hasTouch: true, viewport: { width: 360, height: 752 } });
    const host = `export async function open(canvas) {
      window.requests = 0;
      DeviceMotionEvent.requestPermission = () => new Promise(resolve => { requests++; window.grant = resolve; });
      return (${motion})(canvas, new AbortController().signal,
        (target, name, act) => target.addEventListener(name, act), () => true, () => {});
    }`;
    await page.route('https://dice.test/**', route => route.fulfill(route.request().url().endsWith('host.mjs')
      ? { contentType: 'text/javascript', body: host } : { path: 'game/fixtures/dice/web/index.html' }));
    await page.goto('https://dice.test/');
    for (const target of ['label', 'input']) {
      await page.tap(target);
      await page.tap(target);
      await page.evaluate(() => grant('granted'));
      assert.equal(await page.isChecked('input'), false);
      assert.match(await page.innerText('#status'), /disabled/);
    }
    assert.equal(await page.evaluate(() => requests), 2);
  });
  if (result.error) throw result.error;
  assert.equal(result.status, 0);
}, 60000);
