import { expect,test } from '@playwright/test';
import { mkdir, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import pixelmatch from 'pixelmatch';
import { PNG } from 'pngjs';

for (const [width,height] of [[1440,900],[1366,768]]) {
  for (const viewer of [false,true]) {
    const scene = viewer ? 'viewer' : 'library';
    test(scene + ' ' + width + '×' + height, async ({page},testInfo) => {
      const directory = process.env.LUCIVEHO_SCREENSHOTS ?? testInfo.outputDir;
      await mkdir(directory,{recursive:true});
      await page.setViewportSize({width,height});
      await page.goto('/mockups/styles/07-prism' + (viewer ? '-viewer' : '') + '.html');
      await expect(page.locator(viewer ? '.shot' : '.tile img').first()).toBeVisible();
      const original = await page.screenshot({path:join(directory,`prism-${scene}-${width}-reference.png`)});
      if (!viewer) {
        await page.mouse.wheel(0,600);
        await expect.poll(() => page.evaluate(() => window.scrollY)).toBeGreaterThan(300);
      }
      await page.goto('/?prism' + (viewer ? '&viewer' : ''));
      if (viewer) {
        await expect(page.locator('.viewer .shot')).toBeVisible();
        await expect(page.locator('.viewer .shot')).toHaveClass(/contain/);
        await page.getByRole('button',{name:'Показать кадр целиком'}).click();
        await expect(page.locator('.film img')).toHaveCount(10);
      } else {
        await expect(page.locator('.dock')).toContainText('7 файлов, 186 МБ');
        await expect(page.locator('.tile img').first()).toBeVisible();
        await expect(page.locator('.stack img')).toHaveCount(3);
        await expect.poll(() => page.locator('.virtual-line .tile').evaluateAll((tiles) => {
          const galleryBottom = document.querySelector('.gallery')!.getBoundingClientRect().bottom;
          const inView = tiles.filter((tile) => tile.getBoundingClientRect().top < galleryBottom);
          return inView.length >= 10 && inView.every((tile) => {
            const image = tile.querySelector('img');
            return image?.complete && image.naturalWidth > 0;
          });
        })).toBe(true);
      }
      await expect.poll(() => page.locator(viewer ? '.film' : '.dock').evaluate((e) => getComputedStyle(e).getPropertyValue('--optics'))).toContain('url(');
      await page.evaluate(async () => { await Promise.all([...document.images].map((image) => image.decode().catch(() => {}))); });
      const updated = await page.screenshot({path:join(directory,`prism-${scene}-${width}-app.png`)});
      const a = PNG.sync.read(original);
      const b = PNG.sync.read(updated);
      const comparedHeight = viewer ? height : await page.locator('.gallery').evaluate((gallery) => {
        const bottom = gallery.getBoundingClientRect().bottom;
        if (bottom > document.querySelector('.dock')!.getBoundingClientRect().top) throw Error('Copy panel covers the gallery');
        return Math.floor(bottom);
      });
      const end = width * comparedHeight * 4;
      const diff = new PNG({width,height:comparedHeight});
      const pixels = pixelmatch(a.data.subarray(0,end),b.data.subarray(0,end),diff.data,width,comparedHeight,{threshold:.18});
      const rate = pixels / (width * comparedHeight);
      console.log(scene,width,height,`difference ${(100*rate).toFixed(2)}%`);
      await writeFile(join(directory,`prism-${scene}-${width}-diff.png`),PNG.sync.write(diff));
      expect(rate).toBeLessThan(.04);
      if (viewer) {
        await page.keyboard.press('Escape');
        await expect(page.locator('.viewer')).toHaveCount(0);
        await expect(page.locator('.dock')).toContainText('Выбрано 6');
        await expect(page.locator('svg filter')).toHaveCount(1);
      }
    });
  }
}

test('keyboard, double click, and filtered selection', async ({page}) => {
  await page.setViewportSize({width:1440,height:900});
  await page.goto('/?prism');
  const boat = page.getByRole('button',{name:'IMG_8376.JPG',exact:true});
  const thumbnailWidth = await boat.locator('img').evaluate(async (node) => {
    const img = node as HTMLImageElement;
    await img.decode();
    return img.naturalWidth;
  });
  await boat.dblclick();
  const original = page.locator('.viewer .shot');
  await expect(original).toHaveClass(/contain/);
  await expect.poll(() => original.evaluate((img) => (img as HTMLImageElement).naturalWidth)).toBeGreaterThan(thumbnailWidth);
  await page.keyboard.press('Escape');
  await expect(page.locator('.dock')).toContainText('Выбрано 6');
  await page.getByRole('button',{name:'Видео',exact:true}).click();
  await expect(page.locator('.dock')).toContainText('Скрыто 5');
  await page.locator('.gallery').focus();
  await page.keyboard.press('Control+a');
  await expect(page.locator('.dock')).not.toContainText('Скрыто');
  await page.keyboard.press('Escape');
  await expect(page.locator('.dock')).toHaveCount(0);
});

test('100000 records stay virtual while scrolling and selecting', async ({page}) => {
  await page.goto('/?mass');
  await expect(page.locator('[data-asset]').first()).toBeVisible();
  await page.locator('.gallery').focus();
  await page.keyboard.press('Control+a');
  await expect(page.locator('.dock')).toContainText(/100\s000/);
  const old = await page.locator('[data-asset]').first().getAttribute('data-asset');
  await page.locator('.gallery').evaluate((e) => { e.scrollTop = e.scrollHeight / 2; });
  await expect(page.locator('[data-asset]').first()).not.toHaveAttribute('data-asset',old!);
  expect(await page.locator('[data-asset]').count()).toBeLessThan(90);
  await page.getByRole('button',{name:'Увеличить миниатюры'}).click();
  await expect(page.locator('.dock')).toContainText(/100\s000/);
  await expect(page.locator('.tile .placeholder').first()).toContainText('Превью недоступно');
});

test('scan batches preserve the visible frame and discard delayed navigation and pages', async ({page}) => {
  await page.addInitScript(() => {
    let command = '';
    let release: (() => void) | undefined;
    Object.assign(window, {
      holdLucivehoResponse: (name: string) => { command = name; release = undefined; },
      lucivehoResponseHeld: () => !!release,
      releaseLucivehoResponse: () => release?.(),
      lucivehoTestResponse: async (name: string) => {
        if (name !== command) return;
        command = '';
        await new Promise<void>((resolve) => { release = resolve; });
      },
    });
  });
  await page.goto('/?mass&scan-test');
  const gallery = page.locator('.gallery');
  const tile = gallery.locator('button[data-asset]');
  const top = () => gallery.evaluate((element) => {
    const edge = element.getBoundingClientRect().top;
    const visible = [...element.querySelectorAll<HTMLButtonElement>('button[data-asset]')]
      .find((button) => button.getBoundingClientRect().bottom > edge);
    return visible ? {id:visible.dataset.asset, offset:Math.round(visible.getBoundingClientRect().top - edge)} : null;
  });
  const control = (message: string) => page.evaluate(message);
  const collectBatch = () => page.evaluate(() => dispatchEvent(new Event('luciveho-test-batch')));
  await expect(tile.first()).toBeVisible();
  await gallery.evaluate((element) => { element.scrollTop = 3200; });
  await expect.poll(async () => (await top())?.id).toBeTruthy();
  const before = await top();
  await collectBatch();
  await expect(page.getByRole('status')).toContainText(/100\s010/);
  await expect.poll(top).toEqual(before);

  await control("holdLucivehoResponse('position')");
  await page.getByRole('button',{name:'Увеличить миниатюры'}).click();
  await expect.poll(() => control('lucivehoResponseHeld()')).toBe(true);
  await gallery.evaluate((element) => { element.scrollTop = 5100; });
  await expect.poll(async () => (await top())?.id).not.toBe(before?.id);
  await control('releaseLucivehoResponse()');
  await expect.poll(() => gallery.evaluate((element) => element.scrollTop)).toBe(5100);

  await control("holdLucivehoResponse('page')");
  await gallery.evaluate((element) => { element.scrollTop = 6800; });
  await expect.poll(() => control('lucivehoResponseHeld()')).toBe(true);
  await gallery.evaluate((element) => { element.scrollTop = 9000; });
  await expect.poll(async () => (await top())?.id).toBeTruthy();
  const after = await top();
  await control('releaseLucivehoResponse()');
  await expect.poll(top).toEqual(after);
  await tile.filter({visible:true}).nth(3).click();
  await expect(page.locator('.dock')).toContainText('Выбрано 1');
});

test('scrolling reuses nearby tiles across visible row changes', async ({page}) => {
  test.setTimeout(60_000);
  await page.addInitScript(() => {
    let pages = 0;
    Object.assign(window, {
      lucivehoTestResponse: (name: string) => { if (name === 'page') pages++; },
      tilePageCount: () => pages,
    });
  });
  await page.goto('/?mass&scan-test');
  await expect(page.locator('.gallery button[data-asset]').first()).toBeVisible({timeout:25_000});
  const before = await page.evaluate<number>('tilePageCount()');
  await page.locator('.gallery').evaluate(async (gallery) => {
    for (let step = 1; step <= 24; step++) {
      gallery.scrollTop = step * 240;
      await new Promise<void>((resolve) => requestAnimationFrame(() => requestAnimationFrame(() => resolve())));
    }
  });
  const requests = await page.evaluate<number>('tilePageCount()') - before;
  console.log({scrollTilePageRequests: requests});
  expect(requests, `Tile page requests during the scroll: ${requests}`).toBeLessThan(9);
  await expect(page.locator('.gallery button[data-asset]').first()).toBeVisible();
});

test('copy progress updates counters without querying or replacing gallery tiles', async ({page}) => {
  await page.addInitScript(() => {
    const requests: string[] = [];
    Object.assign(window, {
      lucivehoTestResponse: (name: string) => { requests.push(name); },
      progressRequests: () => requests.splice(0),
    });
  });
  await page.goto('/?scan-test');
  const firstTile = page.locator('.gallery button[data-asset]').first();
  await expect(firstTile).toBeVisible();
  await firstTile.evaluate((tile) => tile.setAttribute('data-progress-probe', ''));
  await page.evaluate('progressRequests()');
  for (let copied = 1; copied <= 3; copied++) {
    await page.evaluate(() => dispatchEvent(new Event('luciveho-test-progress')));
    await expect(page.getByLabel('Задание копирования')).toContainText(`Скопировано ${copied}`);
  }
  const requests = await page.evaluate<string[]>('progressRequests()');
  expect(requests.filter((name) => name === 'status')).toHaveLength(3);
  expect(requests).not.toContain('query');
  expect(requests).not.toContain('page');
  await expect(firstTile).toHaveAttribute('data-progress-probe', '');
});

test('Prism releases viewer filters and holds heap after repeated scrolls', async ({page},testInfo) => {
  await page.setViewportSize({width:1440,height:900});
  await page.goto('/?prism');
  await expect(page.locator('.dock')).toBeVisible();
  const cdp = await page.context().newCDPSession(page);
  async function heap() {
    await cdp.send('HeapProfiler.collectGarbage');
    return (await cdp.send('Runtime.getHeapUsage')).usedSize;
  }
  async function sampleFrames() {
    return page.locator('.gallery').evaluate(async (gallery) => {
      const times: number[] = [];
      let previous = await new Promise<number>(requestAnimationFrame);
      for (let i = 0; i < 50; i++) {
        gallery.scrollTop = (i < 25 ? i : 50-i) * 55;
        const now = await new Promise<number>(requestAnimationFrame);
        times.push(now - previous);
        previous = now;
      }
      gallery.scrollTop = 0;
      times.sort((a,b) => a-b);
      return times[Math.ceil(times.length * .95)-1];
    });
  }
  const refraction = await sampleFrames();
  const warm = await heap();
  for (let pass = 0; pass < 6; pass++) {
    await page.getByRole('button',{name:'IMG_8376.JPG',exact:true}).dblclick();
    await expect(page.locator('.viewer .shot')).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(page.locator('svg filter')).toHaveCount(1);
  }
  await page.getByRole('button',{name:'Фильтры и настройки копирования'}).click();
  await page.getByRole('checkbox',{name:'Преломление стекла'}).uncheck();
  await page.getByRole('button',{name:'Готово'}).click();
  await expect(page.locator('svg filter')).toHaveCount(0);
  const frost = await sampleFrames();
  const after = await heap();
  const measurement = {refractionP95Ms:refraction, frostP95Ms:frost, warmHeapBytes:warm, afterHeapBytes:after};
  const directory = process.env.LUCIVEHO_SCREENSHOTS ?? testInfo.outputDir;
  await mkdir(directory,{recursive:true});
  await writeFile(join(directory,'chromium-rendering.json'),JSON.stringify(measurement,null,2)+'\n');
  console.log(measurement);
  expect(after-warm).toBeLessThan(8*1024*1024);
});

test('range, keyboard, day and marquee preserve selection semantics', async ({page}) => {
  await page.setViewportSize({width:1440,height:900});
  await page.goto('/?prism');
  const multi = process.platform === 'darwin' ? 'Meta' : 'Control';
  const tiles = page.locator('.tile[data-asset]');
  await expect(tiles.nth(4)).toBeVisible();
  await tiles.nth(0).click();
  await tiles.nth(2).click({modifiers:['Shift']});
  await expect(page.locator('.dock')).toContainText('Выбрано 3');
  await tiles.nth(4).click({modifiers:[multi,'Shift']});
  await expect(page.locator('.dock')).toContainText('Выбрано 5');
  await page.keyboard.press(multi + '+Space');
  await expect(page.locator('.dock')).toContainText('Выбрано 4');
  await page.getByRole('button',{name:'Выбрать день',exact:true}).first().click();
  await expect(page.locator('.dock')).toContainText('Выбрано 10');
  await page.getByRole('button',{name:'Выбрать день',exact:true}).first().click();
  await expect(page.locator('.dock')).toHaveCount(0);

  const first = (await tiles.nth(0).boundingBox())!;
  const second = (await tiles.nth(1).boundingBox())!;
  const x = first.x - 6;
  const y = first.y - 6;
  const endX = second.x + 12;
  const endY = first.y + 35;
  await page.mouse.move(x,y);
  await page.mouse.down();
  await page.mouse.move(endX,endY,{steps:10});
  await page.mouse.up();
  await expect(page.locator('.dock')).toContainText('Выбрано 2');
  await page.keyboard.down(multi);
  await page.mouse.move(x,y);
  await page.mouse.down();
  await page.mouse.move(endX,endY,{steps:10});
  await page.mouse.up();
  await page.keyboard.up(multi);
  await expect(page.locator('.dock')).toHaveCount(0);

  await page.mouse.move(first.x + 12, first.y + 12);
  await page.mouse.down();
  await page.mouse.move(endX, endY, {steps:10});
  await page.mouse.up();
  await expect(page.locator('.dock')).toContainText('Выбрано 2');

  await page.keyboard.down(multi);
  await page.mouse.move(first.x + 12, first.y + 12);
  await page.mouse.down();
  await page.mouse.move(first.x + 30, first.y + 35, {steps:5});
  await page.mouse.up();
  await page.keyboard.up(multi);
  await expect(page.locator('.dock')).toContainText('Выбрано 1');
});
