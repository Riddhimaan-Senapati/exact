import {expect} from 'bun:test';
import {publishedPages} from './support/published-pages.mjs';

const {published} = publishedPages();

// Each shelf keeps the order in which its actions ran.
const shelf = `component App:
  state books = ["A", "B", "C", "D"]
  state heard = ""
  state wide = ""
  state ends = ""
  state mirrored = ""
  state edges = ""
  state cells = ""
  state free = ""
  action scrolled(x: number, y: number):
    heard = (heard.endsWith("scroll ") ? heard : heard + "scroll ")
  action settled(e: SnapEvent):
    heard = \`\${heard}\${e.snapTargetInline?.id ?? "none"}:\${e.snapTargetInline?.key ?? "none"}\${e.snapTargetBlock?.id ?? ""} \`
  action ended:
    heard = heard + "end "
  action clear:
    heard = ""
  action insert:
    books = ["A", "N", "B", "C", "D"]
  action wideSettled(e: SnapEvent):
    wide = \`\${wide}\${e.snapTargetInline?.id ?? "none"}:\${e.snapTargetInline?.key ?? "none"}\`
  action endsSettled(e: SnapEvent):
    ends = ends + (e.snapTargetInline?.id ?? "none")
  action mirroredSettled(e: SnapEvent):
    mirrored = mirrored + (e.snapTargetInline?.id ?? "none")
  action edgesSettled(e: SnapEvent):
    edges = \`\${edges}\${e.snapTargetBlock?.id ?? "none"}:\${e.snapTargetBlock?.key ?? "none"} \`
  action cellsSettled(e: SnapEvent):
    cells = \`\${cells}\${e.snapTargetInline?.id ?? "none"},\${e.snapTargetBlock?.id ?? "none"} \`
  action freeSettled(e: SnapEvent):
    free = \`\${free}\${e.snapTargetInline?.id ?? "none"} \`
  view:
    column:
      button "Clear" press=clear
      button "Insert" press=insert
      text heard testId="heard"
      text wide testId="heard-wide"
      text ends testId="heard-ends"
      text mirrored testId="heard-mirrored"
      text edges testId="heard-edges"
      text cells testId="heard-cells"
      text free testId="heard-free"
      scroll testId="shelf" width=240 height=80 overflow-x="scroll" overflow-y="hidden" scroll-snap-type="x mandatory" scroll=scrolled scrollsnapchange=settled scrollend=ended:
        row gap=12:
          for name in books key=\`book-\${name}\`:
            Card(name=name)
      scroll testId="wide" width=240 height=80 overflow-x="scroll" overflow-y="hidden" scroll-snap-type="x mandatory" scrollsnapchange=wideSettled:
        row:
          box id="w1" width=600 height=60 flex-shrink=0 scroll-snap-align="start"
          box id="w2" width=600 height=60 flex-shrink=0 scroll-snap-align="start"
      scroll testId="ends" width=240 height=80 overflow-x="scroll" overflow-y="hidden" scroll-snap-type="x mandatory" scrollsnapchange=endsSettled:
        row gap=12:
          for name in ["p", "q", "r", "s", "t", "u"] key=name:
            box id=name width=60 height=60 flex-shrink=0 scroll-snap-align="center"
      scroll testId="mirrored" direction="rtl" width=240 height=80 overflow-x="scroll" overflow-y="hidden" scroll-snap-type="x mandatory" scrollsnapchange=mirroredSettled:
        row gap=12:
          for name in ["a", "b", "c", "d"] key=name:
            box id=\`m\${name}\` width=144 height=60 flex-shrink=0 scroll-snap-align="start"
      scroll testId="edges" width=240 height=100 scroll-snap-type="y mandatory" scroll-padding-top=20 scrollsnapchange=edgesSettled:
        for year in [1998, 1999, 2000, 2001] key=year:
          row:
            scroll width=100 height=90 overflow-x="scroll" overflow-y="hidden":
              box id=\`inner\${year}\` width=300 height=80 scroll-snap-align="start" scroll-margin-top=10
            box id=\`y\${year}\` width=100 height=90 scroll-snap-align="start" scroll-margin-top=10
      scroll testId="cells" width=200 height=100 overflow-x="scroll" overflow-y="scroll" scroll-snap-type="both mandatory" scrollsnapchange=cellsSettled:
        for y in [0, 1, 2] key=y:
          row:
            for x in [0, 1, 2] key=x:
              box id=\`c\${x}\${y}\` width=200 height=100 flex-shrink=0 scroll-snap-align="start"
      scroll testId="free" width=240 height=80 overflow-x="scroll" overflow-y="hidden" scroll-snap-type="x proximity" scrollsnapchange=freeSettled:
        row gap=1000:
          for name in ["f1", "f2"] key=name:
            box id=name width=100 height=60 flex-shrink=0 scroll-snap-align="start"

component Card(name: string):
  view:
    column id=name testId=name width=144 height=60 flex-shrink=0 scroll-snap-align="center":
      text name
`;

for (const native of [true, false]) {
  published(`a scroller reports the element it snaps to${native ? '' : ' without the browser event'}`,
    `snap-change-${native}`, shelf, '/', async page => {
    if (!native) {
      await page.addInitScript(() => {
        for (const type of [Element, HTMLElement, Document, Window]) delete type.prototype.onscrollsnapchange;
      });
      await page.reload();
    }
    expect(await page.evaluate(() => 'onscrollsnapchange' in document.body)).toBe(native);
    const text = id => page.getByTestId(id).textContent();
    const frames = () => page.evaluate(() => new Promise(done =>
      requestAnimationFrame(() => requestAnimationFrame(() => requestAnimationFrame(done)))));
    const scroll = async (id, left, top = 0) => {
      await page.getByTestId(id).evaluate((node, [left, top]) => new Promise(done => {
        node.addEventListener('scrollend', done, {once: true});
        node.scrollTo(left, top);
      }), [left, top]);
      await frames();
    };
    const left = id => page.getByTestId(id).evaluate(node => node.scrollLeft);
    const press = name => page.getByRole('button', {name}).evaluate(node => node.click());
    await frames();
    expect(await text('heard')).toBe('');

    await scroll('shelf', 100);
    expect(await left('shelf')).toBe(108);
    expect(await text('heard')).toBe('scroll B:book-B end ');
    await press('Clear');
    // A turn back on the way to C.
    await page.getByTestId('shelf').evaluate(node => new Promise(done => {
      node.addEventListener('scrollend', done, {once: true});
      node.scrollTo({left: 264, behavior: 'smooth'});
      const turn = () => {
        if (node.scrollLeft > 130) node.scrollTo({left: 108, behavior: 'smooth'});
        else requestAnimationFrame(turn);
      };
      turn();
    }));
    await page.waitForFunction(() => document.querySelector('[data-testid=shelf]').scrollLeft === 108);
    await page.waitForFunction(() => document.querySelector('[data-testid=heard]').textContent.endsWith('end '));
    expect(await text('heard')).toBe('scroll end ');
    // B stays the snapped element when a card goes in before it.
    await press('Clear');
    await press('Insert');
    await page.waitForFunction(() => document.querySelector('[data-testid=heard]').textContent.endsWith('end '));
    expect(await left('shelf')).toBe(264);
    expect(await text('heard')).toBe('scroll end ');
    await scroll('shelf', 420);
    expect(await text('heard')).toEndWith('C:book-C end ');

    // An element wider than the scroller holds every offset at which it fills it.
    await scroll('wide', 200);
    expect(await text('heard-wide')).toBe('');
    await scroll('wide', 700);
    expect(await text('heard-wide')).toBe('w2:none');
    // t and u both rest at the end, and the first in the document wins.
    await scroll('ends', 9999);
    expect(await text('heard-ends')).toBe('t');
    await scroll('mirrored', -150);
    expect(await text('heard-mirrored')).toBe('mb');
    // Padding and margin move the stop. A snap area of an inner scroller does not count.
    await scroll('edges', 0, 70);
    expect(await text('heard-edges')).toBe('y1999:1999 ');
    // Each axis answers for itself: the first cell of the column, and the first of the row.
    await scroll('cells', 200, 200);
    expect(await text('heard-cells')).toBe('c10,c02 ');
    await scroll('free', 500);
    expect(await text('heard-free')).toBe('none ');
  });
}
