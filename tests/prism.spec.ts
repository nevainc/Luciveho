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
        await expect(page.locator('.film img')).toHaveCount(10);
      } else {
        await expect(page.locator('.dock')).toContainText('7 файлов, 186 МБ');
        await expect(page.locator('.tile img').first()).toBeVisible();
      }
      await expect.poll(() => page.locator(viewer ? '.film' : '.dock').evaluate((e) => getComputedStyle(e).getPropertyValue('--optics'))).toContain('url(');
      await page.evaluate(async () => { await Promise.all([...document.images].map((image) => image.decode().catch(() => {}))); });
      const updated = await page.screenshot({path:join(directory,`prism-${scene}-${width}-app.png`)});
      const a = PNG.sync.read(original);
      const b = PNG.sync.read(updated);
      const diff = new PNG({width,height});
      const pixels = pixelmatch(a.data,b.data,diff.data,width,height,{threshold:.18});
      const rate = pixels / (width * height);
      console.log(scene,width,height,`difference ${(100*rate).toFixed(2)}%`);
      await writeFile(join(directory,`prism-${scene}-${width}-diff.png`),PNG.sync.write(diff));
      expect(rate).toBeLessThan(.24);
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
  await boat.dblclick();
  await expect(page.locator('.viewer .shot')).toBeVisible();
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
