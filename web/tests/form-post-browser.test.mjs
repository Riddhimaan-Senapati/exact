import {afterAll, beforeAll, expect, test} from 'bun:test';
import {mkdtempSync, readFileSync, rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {suiteBrowser} from '../../tools/browser/launch.mjs';
import {literalSource} from './route-loading/admission-fixtures.mjs';
import {inBrowser, publishLiteral} from './route-loading/literal-browser.mjs';
import {webPublisher} from './support/browser.mjs';
import {prose} from './support/published-pages.mjs';

const app = (body, {route = 'b "/b"', reads = 'name', counts = false, names = ['home', 'b']} = {}) => `routes nav:
  home "/"
  ${route}
  notfound render=build
component App:
${counts ? '  state count = 0\n  action increment():\n    count = count + 1\n' : ''}  action follow(url: string):
    nav = go(nav, url)
  view:
    column navigationKey=\`\${top(nav).id}\` navigate=follow:
      h1 \`Page \${top(nav).${reads}}\`
      link "Away" href="/b"
${names.map(name => `      if top(nav).name == "${name}":\n${body}\n`).join('')}`;
const buttons = count => Array.from({length: count}, (_, i) =>
  `        button \`Add ${i} to \${count}\` press=increment`).join('\n');
const literal = literalSource({nested: true});
const literalLink = '        link href=path("item") testId="open"\n          text "Open item"\n';

// Each release page takes visits over with another script, which `script` names in its document.
const pages = [
  ['a page with its router', app('        text "Small"'), 'function routeURL('],
  ['a split page', app(prose, {reads: 'url'}), 'regionRunLink('],
  ['a page before its router', app(prose), '.runLink('],
  ['a sleeping page', app(buttons(40), {route: 'b "/b" ?q: string = ""', counts: true}), 'firstLink('],
  ['a page before its regions', literal, 'const regionPress='],
  ['a page before its regions, without a link', literal.replace(literalLink, ''), 'const regionDoor='],
];

// `outside` presses a button that names its form and stands beside it.
const ways = ['submit', 'requestSubmit', 'press', 'outside'];

// Answers each post, and returns what adds a form to the page and posts it.
async function posts(page, title) {
  await page.route('**/*', route => {
    const request = route.request();
    return request.method() === 'POST'
      ? route.fulfill({contentType: 'text/html', body: `<h1>Received ${request.postData()}</h1>`})
      : route.fallback();
  });
  return async (action, how) => {
    await page.evaluate(([action, how]) => {
      const form = document.createElement('form');
      form.method = 'post';
      form.action = action;
      form.id = 'post';
      form.innerHTML = '<input type="hidden" name="from" value="form">';
      const button = document.createElement('button');
      button.innerHTML = '<span>Post</span>';
      document.body.append(form);
      if (how === 'outside') {
        button.setAttribute('form', form.id);
        document.body.append(button);
      } else form.append(button);
      form[how]?.();
    }, [action, how]);
    if (how === 'press' || how === 'outside') await page.getByRole('button', {name: 'Post', exact: true}).click();
    await page.getByRole('heading', {name: 'Received from=form'}).waitFor()
      .catch(() => { throw Error(`${title}: no post to ${action} by ${how}`); });
    expect(new URL(page.url()).pathname, title).toBe(action);
  };
}

let dir;
const sites = [];
beforeAll(() => {
  dir = mkdtempSync(join(tmpdir(), 'exact-form-post-'));
  const cli = webPublisher(process.env.EXACT_WEB_PUBLISHER);
  for (const [i, [title, source, script]] of pages.entries()) for (const dev of [false, true]) {
    const site = publishLiteral(dir, `site-${i}-${dev}`, source, cli, dev);
    expect(site.ok, JSON.stringify(site.findings)).toBe(true);
    if (!dev) expect(readFileSync(join(site.out, 'index.html'), 'utf8'), title).toContain(script);
    sites.push({title: `${title}, ${dev ? 'development' : 'release'}`, site});
  }
}, 120000);
afterAll(() => { if (dir) rmSync(dir, {recursive: true, force: true}); });

for (const engine of ['chromium', 'firefox', 'webkit']) test(`the browser sends a posted form in ${engine}`, async () => {
  const browser = await suiteBrowser(engine);
  try {
    const results = await Promise.allSettled(sites.map(({title, site}) =>
      inBrowser(browser, site, 'precommit', async ({page, open, errors}) => {
        page.setDefaultTimeout(10000);
        const post = await posts(page, title);
        // A script can send an event to a text, which has no `closest`.
        await open();
        await page.evaluate(() => {
          const text = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT).nextNode();
          for (const type of ['pointerdown', 'focusin', 'input', 'click'])
            text.dispatchEvent(new Event(type, {bubbles: true}));
        });
        expect(errors, title).toEqual([]);
        for (const how of ways) for (const action of ['/sign-out', '/b']) {
          await open();
          await post(action, how);
        }
        // A visit in place starts the page's router. The form then posts to the page's own address.
        await open();
        const inPlace = await page.evaluate(async () => {
          self.stayed = true;
          if (!self.navigation) return false;
          await navigation.navigate('/b').finished;
          return true;
        });
        if (inPlace) {
          expect(await page.evaluate(() => [location.pathname, self.stayed]), title).toEqual(['/b', true]);
          await post('/b', 'press');
        }
        expect(errors, title).toEqual([]);
      })));
    expect(results.filter(row => row.reason).map(row => row.reason.message)).toEqual([]);
  } finally {
    await browser.close();
  }
}, 60000);

test('the browser sends a posted form while the script that several pages share arrives', async () => {
  // Four pages or more share one large script when their views are the same.
  const route = 'b "/b" ?q: string = ""\n  c "/c"\n  d "/d"\n  e "/e"';
  const source = app('', {route, counts: true, names: []}) + buttons(150).replace(/^  /gm, '') + '\n';
  const site = publishLiteral(dir, 'shared', source, webPublisher(process.env.EXACT_WEB_PUBLISHER));
  expect(site.ok, JSON.stringify(site.findings)).toBe(true);
  expect(readFileSync(join(site.out, 'index.html'), 'utf8')).toContain('<script defer src="/regions/');
  const browser = await suiteBrowser('chromium');
  const {promise: held, resolve: release} = Promise.withResolvers();
  try {
    await inBrowser(browser, site, 'precommit', async ({page, open, errors}) => {
      const post = await posts(page, 'a page before its shared script');
      for (const how of ways) {
        // The post ends this load, which waits for the held script.
        const load = open('/', {waitDoor: false}).catch(() => {});
        await page.getByRole('heading', {name: 'Page home'}).waitFor();
        await post('/sign-out', how);
        await load;
      }
      expect(errors).toEqual([]);
    }, {transfer: () => held.then(() => new Response(null, {status: 404}))});
  } finally {
    release();
    await browser.close();
  }
}, 60000);
