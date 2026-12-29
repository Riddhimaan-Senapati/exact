// Shakes of the phone, in the page of a game with a control that names one.
import { recognizer, watch } from '../web/shake.mjs';

/** Calls `found` once a shake while `active`, until `signal` ends. Its `update` reads `active` again. */
export default (canvas, found, signal, active) => {
  const shaken = watch(recognizer, found, signal, active);
  shaken.want(true);
  // Safari sends no motion, not even an empty sample, until a press on the page allowed it.
  if (!globalThis.DeviceMotionEvent?.requestPermission) return shaken;
  let sampled = false;
  addEventListener('devicemotion', () => { sampled = true; }, { once: true });
  setTimeout(() => {
    if (sampled || signal.aborted) return;
    const allow = document.createElement('button');
    allow.textContent = 'Allow shake';
    allow.style.cssText = 'position:fixed;left:12px;top:12px;padding:10px 14px;border-radius:20px;background:#0009;border:2px solid #fff9;color:#fff;font:600 15px system-ui;z-index:1';
    allow.addEventListener('click', () => { shaken.allow().catch(error => console.error(error)); allow.remove(); canvas.focus(); });
    document.body.append(allow);
  }, 1000);
  return shaken;
};
