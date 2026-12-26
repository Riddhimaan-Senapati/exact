// LLP 1212 D2: a routed picker returns a value to the visit that opened it.
import {expect} from 'bun:test';
import {readFileSync} from 'node:fs';
import {join} from 'node:path';
import {prose, publishedPages} from './support/published-pages.mjs';

const {published} = publishedPages();
const picker = readFileSync(join(import.meta.dir, '../../apple/tool/tests/navigation/visit_picker.contract'), 'utf8');
const replace = (source, from, to) => {
  expect(source).toContain(from);
  return source.replaceAll(from, to);
};
const by = (page, part) => page.locator(`[data-testid^="${part}-"]`).filter({visible: true}).last();
const press = (page, part) => by(page, part).click();
const drafts = page => page.locator('[data-testid^="draft-"]').allTextContents();
const path = page => new URL(page.url()).pathname;
const shown = async (page, part, draft) => {
  await by(page, part).waitFor();
  if (draft) await page.waitForFunction(text => [...document.querySelectorAll('[data-testid^="draft-"]')]
    .some(node => node.textContent === text), draft);
};
const open = async page => {
  await press(page, 'show');
  await shown(page, 'select');
  expect(path(page)).toBe('/pick');
};
const select = async (page, draft) => {
  await press(page, 'select');
  await shown(page, 'show', draft);
  expect(path(page)).toBe('/');
};

const rows = text => prose.replaceAll('        text', text);
const forms = {
  'one page': picker,
  'an app with a password': replace(picker, '      input bind=title', '      input type="password" bind=secret aria-label="Password"\n      input bind=title')
    .replace('  state title = "Draft"', '  state title = "Draft"\n  state secret = ""'),
  'long pages': replace(replace(picker, '      button "Cancel"', `${rows('      text')}\n      button "Cancel"`),
    '      button "Leave"', `${rows('      text')}\n      button "Leave"`),
  'pages rendered at the build': replace(replace(picker, 'edit "/" Editor', 'edit "/" Editor render=build'),
    'modal Picker', 'Picker render=build'),
};
for (const [form, source] of Object.entries(forms)) {
  const name = form.replaceAll(' ', '-');
  published(`a picker returns its value once, to the editor below it: ${form}`, name, source, '/', async page => {
    await shown(page, 'show');
    await by(page, 'title').fill('Unsaved');
    const entries = await page.evaluate(() => navigation.entries().length);
    await open(page);
    await page.goBack();
    await shown(page, 'show', 'Unsaved / Inbox');

    // Forward shows the picker again, but Back has cancelled its visit.
    await page.goForward();
    await shown(page, 'select');
    await select(page, 'Unsaved / Inbox');

    await open(page);
    await press(page, 'cancel');
    await shown(page, 'show', 'Unsaved / Inbox');
    await open(page);
    await select(page, 'Unsaved / Travel');
    expect(await page.evaluate(() => navigation.entries().length)).toBe(entries + 1);

    // Two editors and two pickers have equal addresses.
    await open(page);
    await press(page, 'edit');
    await shown(page, 'show', 'Draft / Inbox');
    await open(page);
    await select(page, 'Draft / Travel');
    await press(page, 'leave');
    await shown(page, 'select');
    await select(page, 'Unsaved / Travel');
  });

  published(`a reloaded picker and one opened by its address only go back: ${form}`, `${name}-direct`, source, '/pick', async page => {
    await shown(page, 'select');
    await select(page, 'Draft / Inbox');
    await open(page);
    await page.reload();
    await shown(page, 'select');
    await select(page, 'Draft / Inbox');
    await open(page);
    await select(page, 'Draft / Travel');
    // The browser keeps a visit's state only in an app without a sensitive field.
    await page.reload();
    await shown(page, 'show', form.includes('password') ? 'Draft / Inbox' : 'Draft / Travel');
  });
}

published('Escape closes the sheet and cancels', 'escape', picker, '/', async page => {
  await shown(page, 'show');
  await open(page);
  await page.keyboard.press('Escape');
  await shown(page, 'show', 'Draft / Inbox');
  expect(path(page)).toBe('/');
  await open(page);
  await select(page, 'Draft / Travel');
});

published('each tab delivers to its own editor', 'tabs', picker, '/', async page => {
  await shown(page, 'show');
  const second = await page.context().newPage();
  await second.goto(page.url());
  await shown(second, 'show');
  await open(page);
  await open(second);
  await select(second, 'Draft / Travel');
  expect(await drafts(page)).not.toContain('Draft / Travel');
  await select(page, 'Draft / Travel');
});

const counted = picker
  .replace('  state deck = "Inbox"', '  state deck = 1\n  state note = "None"')
  .replace('  action choose(value: string):\n    deck = value', '  action choose(value: number):\n    note = "Skipped"\n    note = `Was ${deck}`\n    deck = deck + value')
  .replace('/ ${deck}', '/ ${deck} / ${note}')
  .replace('  action select:\n    nav = back(nav, result="Travel")', '  state step = 0\n  action add:\n    step = step + 1\n  action select(by: number):\n    nav = back(nav, result=by / step)')
  .replace('press=select ', 'press=select(6) ')
  .replace('      button "Cancel"', '      button "Add" press=add testId=`add-${visitId}`\n      button "Cancel"');
published('a receiver reads its own draft, and a value it cannot take changes nothing', 'number', counted, '/', async page => {
  await shown(page, 'show');
  await open(page);
  // Six divided by zero is no number that the draft can hold, so the picker stays.
  await press(page, 'select');
  await page.waitForTimeout(100);
  expect(path(page)).toBe('/pick');
  await press(page, 'add');
  await press(page, 'add');
  await select(page, 'Draft / 4 / Was 1');
});

const guarded = picker
  .replace('  edit "/" Editor:', '  edit "/" Editor:\n    when open else redirect login')
  .replace('modal Picker', 'modal Picker\n  login "/login"')
  .replace('component App:\n', 'component App:\n  state open = true\n  action lock:\n    open = false\n')
  .replace('      outlet', '      button "Lock" press=lock\n      if top(nav).name == "login":\n        h1 "Login"\n      outlet');
// The editor cannot show twelve shared by none, so the whole turn is refused after the delivery.
const shared = replace(counted, 'result=by / step', 'result=step')
  .replace('  action leave:', '  derive share = 12 / deck\n  action leave:')
  .replace('deck = deck + value', 'deck = value')
  .replace('/ ${deck} / ${note}', '/ ${share}');
published('a refused turn keeps the receiver for the next choice', 'refused', shared, '/', async page => {
  await shown(page, 'show');
  await open(page);
  await press(page, 'select');
  await page.waitForTimeout(100);
  await press(page, 'add');
  await press(page, 'add');
  await select(page, 'Draft / 6');
});

const steps = readFileSync(join(import.meta.dir, '../../contract/tests/fixtures/editor-steps.contract'), 'utf8')
  .replace('  action pick:\n    nav = push(nav, path("./picker"))',
    '  state deck = "Inbox"\n  action choose(value: string):\n    deck = value\n  action pick:\n    nav = push(nav, path("./picker"), result=choose)')
  .replace('      link "Sentence" href=path("./sentence")', '      text deck testId="deck"')
  .replace(/nav = back\(nav\)(?=\n  view:\n    column position="absolute" inset=0:\n      button "Done")/, 'nav = back(nav, result="Travel")');
for (const route of ['cards', 'archive']) {
  published(`a picker of a fragment returns to its editor in ${route}`, `steps-${route}`, steps, `/${route}/7/edit`, async page => {
    await page.getByTestId('pick').click();
    await page.getByRole('button', {name: 'Done'}).click();
    await page.getByText('Travel', {exact: true}).waitFor();
    expect(path(page)).toBe(`/${route}/7/edit`);
  });
}

// A page that sends requests runs its turns in another form of the script.
const sending = replace(replace(picker, 'component App:\n',
  'source save(name: string) -> string:\n  method "POST"\n  url "https://requests.example/save"\n  body json\n\ncomponent App:\n'),
  '  action leave:\n', '  mutation saved as shape string then show\n  action store:\n    send saved = save(title)\n  action leave:\n')
  .replace('      button "Leave"', '      button "Save" press=store testId=`store-${visitId}`\n      button "Leave"');
published('a picker that a reply opens returns its value', 'sending', sending, '/', async page => {
  await page.route('https://requests.example/**', route => route.fulfill({
    json: 'saved', headers: {'access-control-allow-origin': '*', 'access-control-allow-headers': '*'}}));
  await shown(page, 'show');
  await by(page, 'title').fill('Unsaved');
  await press(page, 'store');
  await shown(page, 'select');
  await select(page, 'Unsaved / Travel');
});

published('a guard that sends the visitor elsewhere drops the receiver', 'guard', guarded, '/', async page => {
  await shown(page, 'show');
  await open(page);
  await page.getByRole('button', {name: 'Lock'}).evaluate(button => button.click());
  await page.getByRole('heading', {name: 'Login'}).waitFor();
  expect(path(page)).toBe('/login');
});
