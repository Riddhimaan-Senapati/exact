// The page builder includes this function only for a game with a Shake binding.
export function motion(target, signal, listen, active, triggerShake) {
  let enabled = false, pending, timer, stream;
  const focused = () => !signal.aborted && document.hasFocus() && target.contains(document.activeElement) && active();
  const valid = a => a && Number.isFinite(a.x) && Number.isFinite(a.y) && Number.isFinite(a.z);
  const finish = status => {
    clearTimeout(timer);
    if (status === 'enabled') enabled = true;
    else { stream?.abort(); stream = undefined; }
    pending?.(status);
    pending = undefined;
  };
  const stop = () => finish('inactive');
  const start = () => {
    const owner = new AbortController();
    stream = owner;
    const since = performance.now();
    let peak, quiet = -Infinity, gx = 0, gy = 0, gz = 0;
    window.addEventListener('devicemotion', event => {
      const t = event.timeStamp;
      if (owner.signal.aborted || !Number.isFinite(t) || t < since) return;
      if (!focused()) return stop();
      const linear = event.acceleration, a = valid(linear) ? linear : event.accelerationIncludingGravity;
      if (!valid(a)) return;
      if (pending) finish('enabled');
      let { x, y, z } = a;
      if (a !== linear) {
        // Learn gravity near 1 g so it cannot mask a vertical return stroke.
        if (Math.abs(Math.hypot(x, y, z) - 9.81) < 1.5) {
          const weight = gx || gy || gz ? 0.1 : 1;
          gx += (x - gx) * weight;
          gy += (y - gy) * weight;
          gz += (z - gz) * weight;
        }
        x -= gx; y -= gy; z -= gz;
      }
      // Two opposing peaks of 14 m/s² within 250 ms, then 600 ms of quiet.
      if (x * x + y * y + z * z < 196) return;
      if (t < quiet) { quiet = t + 600; return; }
      if (peak && t - peak.t <= 250 && t > peak.t && x * peak.x + y * peak.y + z * peak.z < -98) {
        quiet = t + 600;
        peak = undefined;
        triggerShake(event);
      } else peak = { t, x, y, z };
    }, { signal: owner.signal });
  };
  const sync = () => {
    if (!focused()) stop();
    else if (enabled && !stream) start();
  };
  for (const [element, event] of [[window, 'blur'], [window, 'pagehide'], [target, 'focusout'], [document, 'freeze']]) listen(element, event, stop);
  for (const [element, event] of [[window, 'focus'], [window, 'pageshow'], [target, 'focusin'], [document, 'resume'], [document, 'visibilitychange']]) listen(element, event, sync);
  signal.addEventListener('abort', stop, { once: true });

  const shake = async on => {
    stop();
    enabled = false;
    if (!on) return 'disabled';
    if (!focused()) return 'inactive';
    const sensor = window.DeviceMotionEvent;
    if (!window.isSecureContext || !sensor) return 'unavailable';
    const policy = document.permissionsPolicy ?? document.featurePolicy;
    if (policy && (!policy.allowsFeature('accelerometer') || !policy.allowsFeature('gyroscope'))) return 'denied';
    return new Promise(resolve => {
      pending = resolve;
      const listenIfGranted = grant => {
        if (pending !== resolve) return;
        if (!focused()) return stop();
        if (grant !== 'granted') return finish('denied');
        start();
        timer = setTimeout(() => { if (pending === resolve) finish('unavailable'); }, 2000);
      };
      try {
        if (sensor.requestPermission) sensor.requestPermission().then(listenIfGranted, () => listenIfGranted('denied'));
        else listenIfGranted('granted');
      } catch {
        finish('denied');
      }
    });
  };
  return { shake, sync, triggerShake: () => triggerShake() };
}
