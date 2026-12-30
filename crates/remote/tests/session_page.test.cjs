// The Session page's note layouts and launch countdown, without a browser:
// node --test crates/remote/tests/session_page.test.cjs
const { test } = require('node:test');
const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const { join } = require('node:path');
const vm = require('node:vm');

const html = readFileSync(join(__dirname, '../src/page.html'), 'utf8');
// Just the functions under test, with what they read.
function pick(name) {
  const at = html.indexOf(`function ${name}(`);
  assert.ok(at >= 0, name);
  let depth = 0, i = html.indexOf('{', at);
  for (; i < html.length; i++) {
    if (html[i] === '{') depth++;
    if (html[i] === '}' && --depth === 0) break;
  }
  return html.slice(at, i + 1);
}
function line(start) {
  const at = html.indexOf(start);
  assert.ok(at >= 0, start);
  return html.slice(at, html.indexOf('\n', at));
}
function load(sv) {
  const ctx = vm.createContext({ sv, esc: s => String(s) });
  vm.runInContext([line('const NOTE_NAMES'), line('const baseNote'), line('const inScale'), pick('quantBeats'), pick('gridCells'), pick('pianoCells')].join('\n'), ctx);
  return ctx;
}
const MINOR = { key_root: 0, scale_steps: [0, 2, 3, 5, 7, 8, 10] };
// The notes a layout puts on its pads, bottom row first.
function notes(ctx, s, rows) {
  const play = { innerHTML: '', offsetWidth: 800 };
  ctx.gridCells(play, s, rows);
  const all = [...play.innerHTML.matchAll(/data-p="(\d+)"/g)].map(m => +m[1]);
  const out = [];
  for (let r = rows - 1; r >= 0; r--) out.push(all.slice(r * 8, r * 8 + 8));
  return out;
}

test('launch quantize labels become beats, triplets included', () => {
  const { quantBeats } = load({});
  assert.equal(quantBeats('None'), 0);
  assert.equal(quantBeats('1 Bar'), 4);
  assert.equal(quantBeats('8 Bars'), 32);
  assert.equal(quantBeats('1/4'), 1);
  assert.equal(quantBeats('1/16'), 0.25);
  assert.ok(Math.abs(quantBeats('1/8T') - 1 / 3) < 1e-9);
});

test('in key, each row starts a fourth above the one below, as on Push', () => {
  const ctx = load({ oct: 3, chrom: false, lay: '4ths' });
  const [first, second] = notes(ctx, MINOR, 4);
  // C minor from middle C (C3 = 60, as in Live).
  assert.deepEqual(first, [60, 62, 63, 65, 67, 68, 70, 72]);
  assert.equal(second[0], 65);
});

test('chromatic rows are a fourth apart and keep every note', () => {
  const ctx = load({ oct: 3, chrom: true, lay: '4ths' });
  const [first, second] = notes(ctx, MINOR, 4);
  assert.deepEqual(first, [60, 61, 62, 63, 64, 65, 66, 67]);
  assert.equal(second[0], 65);
  const thirds = load({ oct: 3, chrom: true, lay: '3rds' });
  assert.equal(notes(thirds, MINOR, 4)[1][0], 64);
  const seq = load({ oct: 2, chrom: false, lay: 'seq' });
  // Sequential: row two carries on where row one stopped.
  assert.deepEqual(notes(seq, MINOR, 2).map(r => r[0]), [48, 62]);
});

test('the piano marks notes outside the scale and the root', () => {
  const ctx = load({ oct: 3 });
  const play = { innerHTML: '', offsetWidth: 800 };
  ctx.pianoCells(play, MINOR, 1);
  assert.match(play.innerHTML, /class="w root" data-p="60"/);
  assert.match(play.innerHTML, /class="w out" data-p="64"/);
  assert.match(play.innerHTML, /class="b" data-p="63"/);
  assert.match(play.innerHTML, /class="b out" data-p="61"/);
});
