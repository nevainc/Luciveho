"use strict";

const variant = Number(document.body.dataset.variant);
const $ = selector => document.querySelector(selector);
const app = $("#app");
const icons = {
  phone: '<rect x="7" y="2.5" width="10" height="19" rx="2"/><path d="M10 5h4m-3 13.5h2"/>',
  photo: '<rect x="3" y="4" width="18" height="16" rx="2"/><circle cx="9" cy="9" r="1.5"/><path d="m3 17 5-4 3 2 4-5 6 6"/>',
  video: '<rect x="3" y="6" width="12" height="12" rx="2"/><path d="m15 10 6-3v10l-6-3"/>',
  grid: '<rect x="4" y="4" width="6" height="6" rx="1"/><rect x="14" y="4" width="6" height="6" rx="1"/><rect x="4" y="14" width="6" height="6" rx="1"/><rect x="14" y="14" width="6" height="6" rx="1"/>',
  panel: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M9 4v16"/>',
  tray: '<path d="M4 13 7 6h10l3 7v5H4z"/><path d="M4 13h5l1 2h4l1-2h5"/>',
  calendar: '<rect x="4" y="5" width="16" height="15" rx="2"/><path d="M4 10h16M8 3v4m8-4v4"/>',
  folder: '<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v9a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1z"/>',
  copy: '<rect x="8" y="8" width="12" height="12" rx="2"/><path d="M16 5a1 1 0 0 0-1-1H6a2 2 0 0 0-2 2v9a1 1 0 0 0 1 1"/>',
  check: '<path d="m5 12 4 4L19 6"/>',
  close: '<path d="m6 6 12 12M6 18 18 6"/>',
  minus: '<path d="M5 12h14"/>',
  plus: '<path d="M5 12h14m-7-7v14"/>',
  max: '<rect x="6" y="6" width="12" height="12" rx=".7"/>',
  left: '<path d="m14 6-6 6 6 6"/>',
  right: '<path d="m10 6 6 6-6 6"/>',
  down: '<path d="m6 9 6 6 6-6"/>',
  more: '<circle cx="5" cy="12" r="1"/><circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/>',
  info: '<circle cx="12" cy="12" r="9"/><path d="M12 11v5m0-8h.01"/>',
  alert: '<path d="m12 4 9 16H3zM12 10v4m0 3h.01"/>',
  live: '<circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="5"/><circle cx="12" cy="12" r="1"/>',
  clock: '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>'
};
function icon(name) {
  return `<svg class="ic" aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor"
    stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round">${icons[name] || ""}</svg>`;
}
function button(action, name, options = {}) {
  const { glyph, className = "", iconOnly = false, extra = "" } = options;
  return `<button type="button" class="${className}${iconOnly ? " icon" : ""}" data-action="${action}"
    ${iconOnly ? `aria-label="${name}" title="${name}"` : ""} ${extra}>${glyph ? icon(glyph) : ""}${iconOnly ? "" : name}</button>`;
}
const glyphButton = (action, name, glyph, className) => button(action, name, { glyph, iconOnly: true, className });
const filters = [
  ["all", "Все", "grid"],
  ["photos", "Фото", "photo"],
  ["videos", "Видео", "video"],
  ["new", "Ещё не копировались", "clock"]
];
const filterName = value => filters.find(filter => filter[0] === value)[1];
const history = new Map(), selection = new Selection(history);
const state = {
  items: baseMedia, byId: new Map(), visible: [], indices: new Map(), months: [],
  filter: "all", folder: "", folderMode: "flat", focus: null, anchor: null,
  screen: "ready", scan: null, fault: null, noPreview: false, job: null,
  zoom: variant === 6 ? 1 : 2, review: variant === 4, returnTo: null,
  sideOpen: window.innerWidth > 500, trayOpen: window.innerWidth > 500, railOpen: window.innerWidth > 500,
  expandedYears: new Set(["2025", "2024"]), collapsedDays: new Set(), lastClick: null
};
let rows = [], idToRow = new Map(), dayToRow = new Map(), monthToRow = new Map();
let positions = new Map(), renderedRows = "", dimensions = null, stats = null;
let scanTimer = 0, jobTimer = 0, connectionTimer = 0, paintFrame = 0;
let dragging = null, dragFrame = 0, blockClick = false, railScrubbing = false;
let railMonth = "", lastTopMonth = "";
let dialogReturn = null, openDialogContent = null, galleryFocused = false;
const zoomNames = variant === 6 ? ["Месяцы", "Компактно", "Стандартно", "Крупно", "Очень крупно"]
  : ["Минимально", "Компактно", "Стандартно", "Крупно", "Очень крупно"];
const defaultCompare = new URLSearchParams(location.search).get("state") === "compare";

app.innerHTML = `
  <header class="windowbar">
    <strong class="wordmark">Luciveho</strong>
    <span class="demo" title="Операции с устройством и файлами имитируются">Демонстрация</span>
    <span class="spacer"></span>
    ${button("scenarios", "Сценарии макета", { glyph: "more", className: "titlemenu", extra: 'aria-expanded="false" aria-controls="scenarios"' })}
    <div class="window-buttons">
      ${glyphButton("minimize", "Свернуть окно макета", "minus")}
      ${glyphButton("restore-window", "Изменить размер окна макета", "max")}
      ${glyphButton("close-window", "К списку макетов", "close", "close")}
    </div>
  </header>
  <div class="scenario-panel" id="scenarios" role="region" aria-label="Сценарии макета" hidden>
    <h2>Сценарии макета</h2>
    <div class="scenario-grid">
      ${button("reset", "Свежие кадры · 0", { className: "outline" })}
      ${button("compare", "Сравнение · 24", { className: "outline" })}
      ${button("stress", "30 000 объектов")}
      ${button("scan", "Поиск · остановка на 800")}
      ${button("no-phone", "Нет телефона")}
      ${button("trust", "Запрос доверия")}
      ${button("access", "Нет доступа")}
      ${button("empty", "Пустая медиатека")}
      ${button("partial-scan", "Частичный обход")}
      ${button("missing", "Без части превью")}
    </div>
    <div class="scenario-group">Копирование</div>
    <div class="scenario-grid">
      ${button("fault-disconnect", "Обрыв после 8 файлов")}
      ${button("fault-space", "Не хватает места")}
      ${button("fault-partial", "Ошибка одного файла")}
      ${button("fault-clear", "Снять сбой")}
    </div>
    <div class="scenario-group">Внешний вид</div>
    <div class="scenario-grid">
      ${button("theme-light", "Светлая тема", { className: "active", extra: 'aria-pressed="false"' })}
      ${button("theme-dark", "Тёмная тема", { className: "active", extra: 'aria-pressed="false"' })}
      ${button("theme-auto", "Системная тема", { className: "active", extra: 'aria-pressed="true"' })}
      <a class="button" href="layouts.html">Все макеты</a>
    </div>
  </div>
  <section class="toolbar" aria-label="Управление медиатекой">
    <div class="tool-left">
      ${variant === 2 ? glyphButton("sidebar", "Показать или скрыть библиотеку", "panel") : ""}
      <div class="device"><span class="device-icon">${icon("phone")}</span>
      <div><div class="device-title">iPhone</div><div class="device-state"></div></div></div>
      <span class="sep" id="device-separator"></span>
      <div class="segmented" id="filters" role="group" aria-label="Тип медиа">
        ${filters.slice(0, 3).map(([id, name]) => button("filter-" + id, name, { className: "active", extra: 'aria-pressed="false"' })).join("")}
      </div>
    </div>
    <div class="tool-right" id="gallery-tools">
      ${variant !== 3 ? `<label class="sr" for="period">Перейти к месяцу</label>
        <select id="period" class="period-select"></select>` : glyphButton("rail", "Показать или скрыть шкалу времени", "calendar")}
      ${variant === 5 ? glyphButton("tray", "Показать или скрыть отобранные кадры", "tray") : ""}
      ${variant === 4 ? button("view-mode", "Сетка", { glyph: "grid", className: "outline" }) : ""}
      <div class="zoom-tools" aria-label="Размер миниатюр">
        ${glyphButton("zoom-out", "Уменьшить миниатюры", "minus")}
        <input type="range" id="zoom" min="0" max="4" step="1" aria-label="Размер миниатюр">
        ${glyphButton("zoom-in", "Увеличить миниатюры", "plus")}
      </div>
      <div class="toolbar-copy" id="toolbar-copy"></div>
    </div>
  </section>
  <section class="banner" id="banner" aria-label="Поиск и доступ" hidden></section>
  <div class="workspace">
    <aside class="sidebar" id="library" aria-label="Библиотека" hidden></aside>
    <main class="main">
      <div class="browser-head" id="browser-head">
        <div><h1 id="gallery-heading">Медиатека</h1><p id="gallery-meta" class="num"></p></div>
        <div class="head-actions">
          <div id="head-selection"></div>
          ${glyphButton("about-photos", "Почему видны не все фото?", "info")}
        </div>
      </div>
      <div class="gallery" id="gallery" role="listbox" aria-labelledby="gallery-heading" aria-multiselectable="true" tabindex="0">
        <div class="catalog" id="catalog"></div>
      </div>
      <div class="marquee" hidden></div>
      <section class="review" id="review" aria-label="Большой просмотр" tabindex="0" hidden>
        <div class="review-tools" id="review-tools"></div>
        <div class="review-stage" id="review-stage"></div>
        <div class="review-meta" id="review-meta"></div>
        <div class="strip" id="strip" aria-label="Соседние кадры"></div>
      </section>
      <section class="state-page" id="empty-view" hidden></section>
      <section class="foot" id="foot" aria-label="Выделение и копирование" hidden></section>
    </main>
    <aside class="timeline" id="timeline" aria-label="Шкала времени" hidden>
      <h2>Шкала времени</h2>
      <p class="timeline-caption">По годам и месяцам</p>
      <button type="button" class="timeline-preview" data-action="rail-jump" aria-label="Перейти к месяцу на шкале"></button>
      <div class="timeline-engine">
        <input id="rail" type="range" min="0" max="1" aria-label="Период на шкале времени">
        <div class="timeline-list" id="timeline-list"></div>
      </div>
    </aside>
    <aside class="tray" id="tray" aria-label="Отобранные кадры" hidden>
      <div class="tray-head"><h2>Отобранные кадры</h2>${glyphButton("tray", "Свернуть отобранные кадры", "close")}</div>
      <p class="tray-meta num"></p>
      <div class="tray-body" id="tray-body"></div>
      <div class="tray-copy" id="tray-copy"></div>
    </aside>
  </div>
  <section class="job" id="job" aria-label="Задание копирования" hidden></section>
  <div id="announcement" class="sr" role="status" aria-live="polite"></div>
  <dialog id="dialog" aria-labelledby="dialog-title"></dialog>`;

const gallery = $("#gallery"), catalog = $("#catalog"), review = $("#review"), dialog = $("#dialog");
const currentRule = () => ({ filter: state.filter, folder: state.folder });
const currentItem = () => state.byId.get(state.focus) || state.visible[0];
const connected = () => state.screen === "ready" || state.screen === "partial" || state.screen === "empty";
const collated = () => connected() && state.visible.length > 0;
const isUnavailable = item => state.noPreview && [0, 2, 6, 11].includes(item.id);
const src = (item, thumb = true) => "assets/media/" + item.image + (thumb ? "-t" : "") + ".jpg";
const itemName = item => item.resources[0].name;

function announce(message) {
  $("#announcement").textContent = message;
}
function keepFocus(element, markup) {
  if (element.innerHTML === markup && !element.hasChildNodes()) return;
  const previous = document.activeElement;
  const inSection = element.contains(previous);
  const oldAction = inSection ? previous.dataset.action : "";
  const oldScroll = element.scrollTop;
  element.innerHTML = markup;
  element.scrollTop = oldScroll;
  if (oldAction) [...element.querySelectorAll("[data-action]")].find(node => node.dataset.action === oldAction)?.focus({ preventScroll: true });
}
function clearTimers() {
  clearTimeout(scanTimer);
  clearTimeout(connectionTimer);
  clearInterval(jobTimer);
}
function reset(preset = "reset") {
  clearTimers();
  cancelDrag();
  history.clear();
  Object.assign(state, {
    items: baseMedia, filter: "all", folder: preset === "compare" ? pathDefault : "",
    folderMode: "flat", focus: null, anchor: null, screen: "ready", scan: null, fault: null,
    noPreview: false, job: null, zoom: variant === 6 ? 1 : 2, review: variant === 4, returnTo: null,
    collapsedDays: new Set(), lastClick: null
  });
  selection.replace(preset === "compare" ? compareIds : []);
  if (preset === "stress") state.items = getStressMedia();
  if (preset === "scan") {
    const { photos } = getScanMedia();
    state.items = photos.slice(0, 800);
    state.scan = { photos: 800, videos: 0, paused: true, copyAfter: false };
  }
  if (preset === "partial-scan") {
    state.screen = "partial";
    state.items = baseMedia.slice(0, 73);
  }
  if (preset === "empty") {
    state.screen = "empty";
    state.items = [];
  }
  if (["no-phone", "trust", "access"].includes(preset)) state.screen = preset;
  if (preset === "missing") state.noPreview = true;
  gallery.scrollTop = 0;
  refreshData();
  if (preset === "trust") scheduleTrustCheck();
}
function refreshData(preserve = null) {
  const ordered = [...state.items].sort(mediaOrder);
  state.byId = new Map(ordered.map(item => [item.id, item]));
  state.visible = ordered.filter(item => matches(item, currentRule(), history));
  state.indices = new Map(state.visible.map((item, index) => [item.id, index]));
  const months = new Map();
  for (const item of state.visible) {
    if (!months.has(item.month)) months.set(item.month, { item, count: 0 });
    months.get(item.month).count++;
  }
  state.months = [...months.values()];
  if (!state.indices.has(state.focus)) state.focus = state.visible[0]?.id ?? null;
  paintChrome();
  if (collated() && !state.review) {
    buildRows();
    if (preserve) restoreView(preserve);
    renderRows(true);
  }
  updateSelection();
}
function paintChrome() {
  const hasGallery = collated(), isReview = hasGallery && state.review;
  const deviceState = $(".device-state");
  deviceState.textContent = connected() ? "Подключён" : state.screen === "trust" ? "Ожидает доступа" : "Нет соединения";
  deviceState.classList.toggle("connected", connected());
  const libraryOpen = connected() && variant === 2 && state.sideOpen;
  $("#library").hidden = !libraryOpen;
  $('[data-action="sidebar"]')?.setAttribute("aria-expanded", libraryOpen);
  $("#filters").hidden = !connected() || libraryOpen;
  $("#device-separator").hidden = $("#filters").hidden;
  $("#gallery-tools").hidden = !connected();
  $("#zoom").value = state.zoom;
  $("#zoom").setAttribute("aria-valuetext", zoomNames[state.zoom]);
  $('[data-action="zoom-out"]').disabled = state.zoom === 0;
  $('[data-action="zoom-in"]').disabled = state.zoom === 4;
  $(".zoom-tools").hidden = isReview;
  $("#gallery-heading").textContent = state.filter === "all" ? "Медиатека" : filterName(state.filter);
  $("#gallery-meta").textContent = variant === 6 && state.zoom === 0
    ? number(state.months.length) + " " + plural(state.months.length, "месяц", "месяца", "месяцев") + " · " + objectsText(state.visible.length)
    : objectsText(state.visible.length);
  $("#browser-head").hidden = !hasGallery;
  gallery.hidden = !hasGallery || isReview;
  review.hidden = !isReview;
  $("#empty-view").hidden = hasGallery;
  $("#timeline").hidden = !(connected() && variant === 3 && state.railOpen && hasGallery);
  $("#tray").hidden = !(connected() && variant === 5 && state.trayOpen && hasGallery);
  $('[data-action="rail"]')?.setAttribute("aria-expanded", !$("#timeline").hidden);
  $('[data-action="tray"]')?.setAttribute("aria-expanded", !$("#tray").hidden);
  if (variant === 4) {
    const mode = $('[data-action="view-mode"]');
    mode.innerHTML = icon(isReview ? "grid" : "photo") + (isReview ? "Сетка" : "Большой просмотр");
  }
  for (const [id] of filters.slice(0, 3)) $('[data-action="filter-' + id + '"]').setAttribute("aria-pressed", id === state.filter);
  const period = $("#period");
  if (period) {
    const value = period.value;
    period.innerHTML = '<option value="">К месяцу…</option>' +
      state.months.map(({ item }) => `<option value="${item.month}">${monthText(item.month)}</option>`).join("");
    if (state.months.some(({ item }) => item.month === value)) period.value = value;
  }
  paintLibrary();
  paintTimeline();
  paintBanner();
  paintJob();
  if (!hasGallery) paintEmpty();
  if (isReview) paintReview();
}
function paintBanner() {
  const banner = $("#banner");
  if (state.screen === "partial") {
    banner.hidden = false;
    keepFocus(banner, `${icon("alert")}<strong>Некоторые файлы не удалось проверить</strong>
      ${button("retry-scan", "Повторить поиск")} ${button("copy-found", "Копировать найденные")}`);
    return;
  }
  if (state.scan) {
    const scan = state.scan;
    banner.hidden = false;
    keepFocus(banner, `${icon("clock")}<strong class="num">Найдено ${photosText(scan.photos)}${scan.videos ? " · " + number(scan.videos) + " видео" : ""}.</strong>
      <span>${scan.paused ? "Поиск приостановлен" : "Поиск продолжается"}.</span>
      ${scan.copyAfter ? "<span>Копирование после поиска</span>" : ""}
      ${button("scan-toggle", scan.paused ? "Продолжить поиск" : "Приостановить поиск")}`);
    return;
  }
  banner.hidden = true;
}
function paintEmpty() {
  const contents = {
    "no-phone": [ "Подключите iPhone кабелем", "После подключения фотографии появятся в медиатеке.",
      '<details><summary>Телефон уже подключён?</summary><p>Разблокируйте iPhone, проверьте кабель и USB-порт.</p>' + button("simulate-connect", "Проверить подключение", { className: "outline" }) + "</details>" ],
    trust: ["Разблокируйте iPhone", "Если появится запрос, нажмите «Доверять» или «Разрешить». Luciveho повторит проверку автоматически.",
      button("trust-ok", "Имитировать разрешение", { className: "outline" })],
    access: ["Нет доступа к iPhone", "Для подключения может понадобиться Apple Devices.",
      button("apple-devices", "Установить Apple Devices", { className: "outline" }) + button("simulate-connect", "Проверить снова")],
    disconnected: ["Подключите тот же iPhone", "После подключения можно продолжить начатое копирование.",
      button("reconnect", "Имитировать подключение", { className: "outline" })],
    empty: ["На iPhone пока нет доступных фото", "Здесь появятся снимки, доступные для копирования.",
      button("about-photos", "Почему видны не все фото?")],
    ready: ["В этом разделе пока пусто", "Попробуйте показать всю медиатеку.",
      button("filter-all", "Показать все", { className: "outline" })]
  };
  const [title, body, actions] = contents[state.screen] || contents.ready;
  keepFocus($("#empty-view"), `<span class="state-icon">${icon(connected() ? "photo" : "phone")}</span>
    <h1>${title}</h1><p>${body}</p><div>${actions}</div>`);
}
function paintLibrary() {
  if ($("#library").hidden) return;
  const byYear = new Map();
  for (const month of state.months) {
    const year = month.item.month.slice(0, 4);
    if (!byYear.has(year)) byYear.set(year, []);
    byYear.get(year).push(month);
  }
  const lines = filters.map(([id, name, glyph]) => {
    const count = state.items.reduce((total, item) => total + Number(matches(item, { filter: id, folder: state.folder }, history)), 0);
    return button("filter-" + id, name + `<small>${number(count)}</small>`, {
      glyph, className: "side-row active", extra: `aria-pressed="${state.filter === id}"`
    });
  });
  const periods = [...byYear].map(([year, months]) => {
    const open = state.expandedYears.has(year);
    return `<div class="year-line">
      ${button("year-toggle-" + year, open ? "Свернуть " + year : "Раскрыть " + year, { glyph: open ? "down" : "right", iconOnly: true, extra: `aria-expanded="${open}"` })}
      ${button("month-" + months[0].item.month, year, { className: "side-row strong" })}
    </div>
    ${open ? months.map(({ item, count }) => button("month-" + item.month, monthText(item.month).slice(0, -5) + `<small>${number(count)}</small>`,
      { className: "side-row side-month active", extra: 'aria-current="false"' })).join("") : ""}`;
  });
  keepFocus($("#library"), `<div class="sidebar-head"><h2>Библиотека</h2></div>
    <div class="section-label">Медиатека</div>${lines.join("")}
    <div class="section-label">Годы</div>${periods.join("")}`);
}
function paintTimeline() {
  if ($("#timeline").hidden) return;
  let previousYear = "";
  const markup = state.months.map(({ item }) => {
    const year = item.month.slice(0, 4);
    const heading = previousYear === year ? "" : `<div class="year-label">${year}</div>`;
    previousYear = year;
    return heading + button("month-" + item.month, monthText(item.month).slice(0, -5),
      { className: "active", extra: 'aria-current="false"' });
  }).join("");
  keepFocus($("#timeline-list"), markup);
  $("#rail").max = Math.max(0, state.months.length - 1);
  $("#rail").disabled = state.months.length < 2;
  showRail(lastTopMonth || state.months[0]?.item.month);
}
function showRail(month) {
  const index = Math.max(0, state.months.findIndex(entry => entry.item.month === month));
  const entry = state.months[index];
  if (!entry || $("#timeline").hidden) return;
  railMonth = entry.item.month;
  $("#rail").value = index;
  $("#rail").setAttribute("aria-valuetext", monthText(railMonth));
  $(".timeline-preview").innerHTML = `<img src="${src(entry.item)}" alt=""><span><strong>${monthText(railMonth)}</strong><br>
    <span class="muted">${objectsText(entry.count)}</span></span>`;
}

function buildRows() {
  const width = gallery.clientWidth;
  if (!width || gallery.hidden) return;
  const dense = variant === 6;
  const side = width > 750 ? 21 : 11;
  const gap = dense ? 5 : 6;
  const target = (dense ? [70, 107, 151, 196, 260] : [97, 141, 197, 250, 330])[state.zoom];
  const inner = Math.max(50, width - side * 2);
  const columns = Math.max(1, Math.floor((inner + gap) / (target + gap)));
  const tileWidth = (inner - (columns - 1) * gap) / columns;
  const tileHeight = Math.round(tileWidth * (dense ? .73 : .75));
  dimensions = { width, side, gap, columns, tileWidth, tileHeight };
  rows = [];
  idToRow = new Map();
  dayToRow = new Map();
  monthToRow = new Map();
  positions = new Map();
  let top = dense ? 5 : 0;
  const add = (data, height, after = 0) => {
    const row = { ...data, top, height };
    rows.push(row);
    top += height + after;
    return row;
  };
  if (dense && state.zoom === 0) {
    for (const { item, count } of state.months) {
      monthToRow.set(item.month, add({ kind: "month", item, count }, 65, 6));
    }
  } else {
    for (let first = 0; first < state.visible.length;) {
      const firstItem = state.visible[first];
      let end = first + 1;
      while (state.visible[end]?.day === firstItem.day) end++;
      const collapsed = dense && state.collapsedDays.has(firstItem.day);
      const header = add({ kind: "header", item: firstItem, first, end, collapsed }, dense ? 36 : 35, dense ? 5 : 0);
      dayToRow.set(firstItem.day, header);
      if (!monthToRow.has(firstItem.month)) monthToRow.set(firstItem.month, header);
      if (!collapsed) {
        for (let offset = first; offset < end; offset += columns) {
          const items = state.visible.slice(offset, Math.min(end, offset + columns));
          const row = add({ kind: "tiles", items }, tileHeight, gap);
          items.forEach((item, index) => {
            idToRow.set(item.id, row);
            positions.set(item.id, side + index * (tileWidth + gap));
          });
        }
      }
      top += dense ? 10 : 9;
      first = end;
    }
  }
  catalog.style.height = top + (variant === 1 ? 145 : 14) + "px";
  renderedRows = "";
}
function rowAt(y) {
  let left = 0, right = rows.length;
  while (left < right) {
    const mid = (left + right) >> 1;
    if (rows[mid].top + rows[mid].height < y) left = mid + 1;
    else right = mid;
  }
  return left;
}
function captureView(x, y) {
  if (gallery.hidden || !rows.length) return null;
  const rect = gallery.getBoundingClientRect();
  const localY = y === undefined ? 0 : y - rect.top;
  const absolute = gallery.scrollTop + localY;
  const row = rows[Math.min(rowAt(absolute), rows.length - 1)];
  const index = x === undefined ? 0 : Math.max(0, Math.min(
    row.items?.length - 1 || 0,
    Math.floor((x - rect.left - dimensions.side) / (dimensions.tileWidth + dimensions.gap))
  ));
  const item = row.items?.[index] || row.item;
  return { id: item.id, day: item.day, month: item.month, kind: row.kind,
    fraction: row.kind === "tiles" ? (absolute - row.top) / row.height : 0,
    offset: row.kind === "tiles" ? 0 : absolute - row.top, localY };
}
function restoreView(saved) {
  if (!saved) return;
  const header = saved.kind === "header" ? dayToRow.get(saved.day) : null;
  const row = header || idToRow.get(saved.id) || dayToRow.get(saved.day) || monthToRow.get(saved.month);
  if (row) gallery.scrollTop = row.top + saved.offset + (row.kind === "tiles" ? row.height * saved.fraction : 0) - saved.localY;
}
function tileMarkup(item) {
  let tag = "";
  if (item.type === "video") tag = `<span class="media-tag">${icon("video")}${item.duration}</span>`;
  if (item.type === "live") tag = `<span class="media-tag">${icon("live")}Live</span>`;
  const miniature = isUnavailable(item) ? `<span class="placeholder">${icon("photo")}<span>Нет превью</span></span>`
    : `<img src="${src(item)}" decoding="async" draggable="false" alt="">`;
  const name = (item.type === "video" ? "Видео " : item.type === "live" ? "Live Photo " : "Фото ") + itemName(item);
  return `<div class="tile" id="tile-${item.id}" role="option" aria-selected="${selection.has(item)}" aria-label="${name}"
    aria-setsize="${state.visible.length}" aria-posinset="${state.indices.get(item.id) + 1}" data-id="${item.id}">
    ${miniature}${tag}<span class="frame"></span>
    ${button("mark-" + item.id, "Отметить " + itemName(item), { glyph: "check", className: "mark",
      iconOnly: true, extra: `tabindex="-1" aria-pressed="${selection.has(item)}"` })}</div>`;
}
function rowMarkup(row) {
  const { side, gap, columns } = dimensions;
  const style = `top:${row.top}px;height:${row.height}px;left:${side}px;right:${side}px;`;
  if (row.kind === "tiles") {
    return `<div class="catalog-row" role="presentation" style="${style}grid-template-columns:repeat(${columns},minmax(0,1fr));gap:${gap}px">
      ${row.items.map(tileMarkup).join("")}</div>`;
  }
  if (row.kind === "month") {
    const month = row.item.month;
    return `<div class="catalog-row" style="${style}"><div class="month-summary">
      <img src="${src(row.item)}" alt="">
      ${button("open-month-" + month, monthText(month), { className: "month-open", glyph: "calendar" })}
      <span class="day-count">${objectsText(row.count)}</span>
      ${button("select-month-" + month, "Месяц", { className: "outline active", glyph: "check",
        extra: 'aria-pressed="false" title="Отметить месяц"' })}
    </div></div>`;
  }
  const { day } = row.item;
  return `<div class="catalog-row day-header" role="group" aria-label="${dayText(day)}" style="${style}">
    ${variant === 6 ? button("day-" + day, dayText(day), { className: "day-toggle", glyph: row.collapsed ? "right" : "down",
      extra: `aria-expanded="${!row.collapsed}"` }) : `<span>${dayText(day)}</span>`}
    <span class="day-count num">${objectsText(row.end - row.first)}</span>
    ${variant === 6 ? button("select-day-" + day, "День", { glyph: "check", className: "day-select outline active",
      extra: `aria-pressed="false" title="Отметить день ${dayText(day)}"` }) : ""}
  </div>`;
}
function renderRows(force = false) {
  if (gallery.hidden || !rows.length) return;
  const top = gallery.scrollTop;
  const first = rowAt(Math.max(0, top - 250));
  const end = rowAt(top + gallery.clientHeight + 260);
  const key = first + ":" + end;
  if (force || renderedRows !== key) {
    renderedRows = key;
    keepFocus(catalog, rows.slice(first, end + 1).map(rowMarkup).join(""));
    paintTileSelection();
  }
  const current = rows[Math.min(rowAt(top + 1), rows.length - 1)];
  const month = (current?.item || current?.items?.[0])?.month;
  if (month && month !== lastTopMonth) {
    lastTopMonth = month;
    if (!railScrubbing) showRail(month);
    for (const node of document.querySelectorAll(".side-month, .timeline-list button")) {
      node.setAttribute("aria-current", node.dataset.action === "month-" + month);
    }
  }
}
function queuePaintRows() {
  if (paintFrame) return;
  paintFrame = requestAnimationFrame(() => { paintFrame = 0; renderRows(); });
}
function paintTileSelection() {
  for (const tile of catalog.querySelectorAll(".tile")) {
    const id = Number(tile.dataset.id), selected = selection.has(state.byId.get(id));
    tile.classList.toggle("selected", selected);
    tile.classList.toggle("focused", id === state.focus && galleryFocused);
    tile.setAttribute("aria-selected", selected);
    tile.querySelector(".mark").setAttribute("aria-pressed", selected);
  }
  for (const mark of catalog.querySelectorAll('[data-action^="select-day-"], [data-action^="select-month-"]')) {
    const parts = mark.dataset.action;
    const dataset = groupItems(parts.slice(parts.startsWith("select-day-") ? 11 : 13));
    mark.setAttribute("aria-pressed", dataset.length > 0 && dataset.every(item => selection.has(item)));
  }
  const active = $("#tile-" + state.focus);
  if (active) gallery.setAttribute("aria-activedescendant", active.id);
  else gallery.removeAttribute("aria-activedescendant");
}
function groupItems(period) {
  const row = dayToRow.get(period);
  if (row) return state.visible.slice(row.first, row.end);
  return state.visible.filter(item => item.month === period);
}
function jumpMonth(month, open = false) {
  const entry = state.months.find(value => value.item.month === month);
  if (!entry) return;
  state.focus = entry.item.id;
  state.lastClick = null;
  if (state.review && variant !== 4) closeReview();
  if (open && state.zoom === 0) {
    state.zoom = 1;
    paintChrome();
    buildRows();
  }
  if (state.review) paintReview();
  else {
    const row = monthToRow.get(month);
    if (row) gallery.scrollTop = row.top;
    renderRows();
    gallery.focus({ preventScroll: true });
  }
  showRail(month);
}
function scrollToItem(item) {
  if (!item || gallery.hidden) return;
  if (variant === 6 && (state.zoom === 0 || state.collapsedDays.has(item.day))) {
    state.zoom = Math.max(1, state.zoom);
    state.collapsedDays.delete(item.day);
    paintChrome();
    buildRows();
  }
  const row = idToRow.get(item.id);
  if (!row) return;
  const top = gallery.scrollTop, safe = variant === 1 && stats?.objects ? 100 : 6;
  if (row.top < top + 5) gallery.scrollTop = Math.max(0, row.top - 5);
  else if (row.top + row.height > top + gallery.clientHeight - safe)
    gallery.scrollTop = row.top + row.height - gallery.clientHeight + safe;
  renderRows();
}
function zoomTo(value, x, y) {
  const next = Math.max(0, Math.min(4, value));
  if (next === state.zoom || gallery.hidden) return;
  const old = captureView(x, y);
  state.zoom = next;
  paintChrome();
  buildRows();
  restoreView(old);
  renderRows(true);
}
function folderButton() {
  return button("folder", `<span class="path-text">${escapeHTML(state.folder || "Выбрать папку")}</span>`, {
    glyph: "folder", className: "folder-btn outline",
    extra: `title="${escapeHTML(state.folder ? "Изменить папку · " + state.folder : "Выбрать папку")} " aria-label="${state.folder ? "Изменить папку назначения" : "Выбрать папку назначения"}"`
  });
}
function copyButton() {
  const disabled = !stats.objects || ["running", "paused", "disconnected"].includes(state.job?.status);
  return button("copy", "Скопировать на компьютер", { glyph: "copy", className: "primary", extra: disabled ? "disabled" : "" });
}
const lastMarkup = new WeakMap();
function updateRegion(element, markup) {
  if (lastMarkup.get(element) !== markup) {
    lastMarkup.set(element, markup);
    keepFocus(element, markup);
  }
}
function updateSelection(notify = false) {
  stats = selection.stats(state.items, state.indices);
  const chosen = stats.objects;
  const heading = chosen ? `Выбрано ${number(chosen)} · ${filesText(stats.files)} · ${number(stats.size)} МБ` : "Не выбрано";
  const actions = (classes = "") => button("select-all", "Выбрать всё", { className: classes }) +
    (chosen ? button("clear", "Снять выделение", { className: classes }) : "");
  const hasCatalog = collated() || (connected() && chosen > 0);
  $("#foot").hidden = !hasCatalog || (variant === 1 && !chosen);
  const hidden = stats.hidden
    ? `<button class="hidden-count" type="button" data-action="hidden-selection" aria-label="${number(stats.hidden)} скрыто. Действия с выделением">
      ${stats.hidden === 1 ? "1 выбранный объект скрыт" : "Скрыто: " + objectsText(stats.hidden)}</button>` : "";
  const fixedCopy = variant === 2;
  const trayCopy = variant === 5 && !$("#tray").hidden;
  $("#toolbar-copy").hidden = !fixedCopy;
  updateRegion($("#toolbar-copy"), fixedCopy ? folderButton() + copyButton() : "");
  updateRegion($("#head-selection"), variant === 1 && !chosen && collated() ? actions() : "");
  updateRegion($("#foot"), hasCatalog && !$("#foot").hidden ? `
    <span class="choice num strong">${heading}</span>${hidden}
    ${actions("mini")}${chosen ? glyphButton("summary", "Сводка копирования", "info") : ""}
    <span class="spacer"></span>
    ${!fixedCopy && !trayCopy ? `<div class="foot-path">${folderButton()}${copyButton()}</div>` : ""}
    ${chosen && !trayCopy ? '<span class="selection-note">Фото и видео останутся на iPhone.</span>' : ""}
  ` : "");
  paintTileSelection();
  paintTray();
  if (state.review && !review.hidden) paintReview();
  if (notify) announce(heading + (stats.hidden ? ". Скрыто " + objectsText(stats.hidden) : ""));
}
function paintTray() {
  if ($("#tray").hidden) return;
  const body = $("#tray-body");
  $(".tray-meta").textContent = stats.objects ? objectsText(stats.objects) : "Нет отмеченных кадров";
  if (selection.rule) {
    const excluded = [...selection.excluded].map(id => state.byId.get(id)).filter(Boolean);
    const added = [...selection.added].map(id => state.byId.get(id)).filter(Boolean);
    const compose = (items, action, label) => items.slice(0, 40).map(item =>
      button(action + item.id, label + itemName(item), { className: "side-row" })).join("");
    updateRegion(body, `<div class="tray-empty"><strong>Все · ${filterName(selection.rule.filter)}</strong><br>
      Исключено ${number(excluded.length)} · добавлено ${number(added.length)}</div>
      ${compose(excluded, "include-", "Вернуть ")}${compose(added, "goto-", "Найти ")}`);
  } else {
    const chosen = state.items.filter(item => selection.has(item)).sort(mediaOrder);
    updateRegion(body, chosen.length ? `<div class="tray-list">${chosen.slice(0, 144).map(item => `<div class="tray-tile">
       <button type="button" data-action="goto-${item.id}" aria-label="Найти ${itemName(item)} в медиатеке" title="Перейти к ${itemName(item)}">
         ${isUnavailable(item) ? icon("photo") : `<img src="${src(item)}" loading="lazy" decoding="async" alt="">`}
       </button>
       ${glyphButton("remove-" + item.id, "Убрать " + itemName(item), "close", "tray-remove")}
      </div>`).join("")}</div>${chosen.length > 144 ? button("more-chosen", "Показать остальные выделенные") : ""}`
      : '<p class="tray-empty">Отметьте фотографии в медиатеке, чтобы увидеть их здесь.</p>');
  }
  updateRegion($("#tray-copy"), folderButton() + copyButton() + (stats.objects ? '<span class="selection-note">Фото и видео останутся на iPhone.</span>' : ""));
}

let displayedReviewId = null, loadTurn = 0;
function paintReview() {
  const item = currentItem();
  if (!item || review.hidden) return;
  const index = state.indices.get(item.id) ?? 0;
  $("#review-tools").innerHTML ||= '<span class="review-name"></span><span id="review-actions"></span>';
  $(".review-name").textContent = dayText(item.day) + " · " + (item.type === "video" ? "Видео" : item.type === "live" ? "Live Photo" : "Фото");
  const isSelected = selection.has(item);
  updateRegion($("#review-actions"), button("review-mark", isSelected ? "Снять отметку" : "Отметить", {
    glyph: "check", className: "outline active", extra: `aria-pressed="${isSelected}" title="Ctrl + пробел"`
  }) + glyphButton("details", "Подробности файла", "info") + glyphButton("close-review", "Вернуться к сетке", "close"));
  const stage = $("#review-stage"), renderKey = item.id + ":" + isUnavailable(item);
  if (displayedReviewId !== renderKey) {
    displayedReviewId = renderKey;
    const turn = ++loadTurn;
    updateRegion(stage, (isUnavailable(item)
      ? `<div class="placeholder">${icon("photo")}<strong>Предпросмотр недоступен</strong><span>Файл можно скопировать · ${itemName(item)}</span></div>`
      : `<img class="review-image" src="${src(item)}" alt="${item.type === "video" ? "Кадр из видео" : "Фотография"} ${itemName(item)}">`) +
      button("review-prev", "Предыдущий кадр", { glyph: "left", iconOnly: true, className: "review-nav prev", extra: index === 0 ? "disabled" : "" }) +
      button("review-next", "Следующий кадр", { glyph: "right", iconOnly: true, className: "review-nav next", extra: index === state.visible.length - 1 ? "disabled" : "" }));
    if (!isUnavailable(item)) {
      const full = new Image();
      full.onload = () => {
        if (loadTurn === turn && stage.querySelector(".review-image")) stage.querySelector(".review-image").src = full.src;
      };
      full.src = src(item, false);
    }
  }
  $('[data-action="review-prev"]').disabled = index === 0;
  $('[data-action="review-next"]').disabled = index === state.visible.length - 1;
  updateRegion($("#review-meta"), `<span class="num">${number(index + 1)} из ${number(state.visible.length)}</span>
    <span>${item.type === "video" ? "Кадр из видео · " + item.duration : "← → Листать · Esc К сетке"}</span>`);
  const from = Math.max(0, Math.min(index - 6, state.visible.length - 13));
  updateRegion($("#strip"), state.visible.slice(from, from + 13).map(entry => `<button type="button" data-action="review-to-${entry.id}"
    aria-current="${entry.id === item.id}" aria-label="${itemName(entry)}${selection.has(entry) ? ", отмечено" : ""}">
    ${isUnavailable(entry) ? icon("photo") : `<img src="${src(entry)}" alt="" draggable="false">`}
    ${selection.has(entry) ? `<span class="strip-mark">${icon("check")}</span>` : ""}</button>`).join(""));
}
function openReview(item) {
  if (!item) return;
  state.returnTo = { position: gallery.scrollTop, focus: item.id, anchor: state.anchor };
  state.focus = item.id;
  state.review = true;
  paintChrome();
  review.focus({ preventScroll: true });
}
function closeReview(retainCurrent = false) {
  const bookmark = state.returnTo;
  state.review = false;
  state.returnTo = null;
  if (bookmark && !retainCurrent && state.indices.has(bookmark.focus)) {
    state.focus = bookmark.focus;
    state.anchor = bookmark.anchor;
  }
  paintChrome();
  if (collated()) {
    buildRows();
    if (bookmark && !retainCurrent) gallery.scrollTop = bookmark.position;
    else scrollToItem(currentItem());
    renderRows(true);
    gallery.focus({ preventScroll: true });
  }
}
function reviewStep(step) {
  const index = state.indices.get(state.focus) ?? 0;
  const next = state.visible[Math.max(0, Math.min(state.visible.length - 1, index + step))];
  if (next) {
    state.focus = next.id;
    paintReview();
  }
}
function selectItem(item, { shiftKey = false, ctrlKey = false, metaKey = false } = {}, mark = false) {
  state.focus = item.id;
  const additive = ctrlKey || metaKey;
  if (mark || (additive && !shiftKey)) {
    selection.set(item, !selection.has(item));
    state.anchor = item.id;
    return;
  }
  if (shiftKey) {
    const start = state.indices.get(state.anchor), end = state.indices.get(item.id);
    const range = start === undefined || end === undefined
      ? [item] : state.visible.slice(Math.min(start, end), Math.max(start, end) + 1);
    if (!additive) selection.replace(range.map(entry => entry.id));
    else for (const entry of range) selection.set(entry, true);
    if (start === undefined) state.anchor = item.id;
    return;
  }
  selection.replace([item.id]);
  state.anchor = item.id;
}
function toggleGroup(period) {
  const items = groupItems(period);
  const selected = !items.every(item => selection.has(item));
  for (const item of items) selection.set(item, selected);
  updateSelection(true);
}
function setFilter(filter) {
  if (state.filter === filter) return;
  state.filter = filter;
  state.returnTo = null;
  state.lastClick = null;
  gallery.scrollTop = 0;
  refreshData();
  if (collated()) (state.review ? review : gallery).focus({ preventScroll: true });
}
function selectAll() {
  if (!collated()) return;
  selection.selectAll(currentRule());
  updateSelection(true);
}
function showDialog(title, body) {
  if (!dialog.open) dialogReturn = document.activeElement;
  dialog.innerHTML = `<h2 id="dialog-title">${title}</h2>${body}`;
  openDialogContent = title;
  if (!dialog.open) dialog.showModal();
  else (dialog.querySelector("[autofocus]") || dialog.querySelector("button"))?.focus();
}
const closeDialogButton = () => button("dialog-close", "Закрыть");
function closeDialog() {
  if (dialog.open) dialog.close();
}
dialog.addEventListener("close", () => {
  openDialogContent = null;
  if (dialogReturn?.isConnected && !dialogReturn.disabled) dialogReturn.focus({ preventScroll: true });
  else if (collated()) (state.review ? review : gallery).focus({ preventScroll: true });
});
function showFolder(copyAfter = false, scope = "") {
  showDialog("Папка на компьютере", `<p>Выбор папки в макете имитируется. Фото и видео останутся на iPhone.</p>
    <form id="folder-form" data-copy="${copyAfter}" data-scope="${scope}">
      <label>Путь <input type="text" name="folder" value="${escapeHTML(state.folder || pathDefault)}" required autofocus maxlength="240"></label>
      <label>Расположение файлов
        <select name="mode"><option value="flat" ${state.folderMode === "flat" ? "selected" : ""}>В одну папку</option>
          <option value="dates" ${state.folderMode === "dates" ? "selected" : ""}>По годам и месяцам</option></select>
      </label>
      <p class="error" id="folder-error" hidden>Укажите путь к папке на диске Windows, например D:\\Фото.</p>
      <div class="dialog-actions">${button("folder-default", "Папка «Отпуск»")}
        ${closeDialogButton()}<button type="submit" class="primary">${copyAfter ? "Выбрать и скопировать" : "Выбрать папку"}</button></div>
    </form>`);
}
function showSummary() {
  showDialog("Сводка копирования", `<p><strong>${objectsText(stats.objects)} · ${filesText(stats.files)} · ${number(stats.size)} МБ</strong></p>
    ${stats.hidden ? `<p>Выбрано вне текущего фильтра: ${objectsText(stats.hidden)}.</p>` : ""}
    <dl><dt>Папка</dt><dd>${escapeHTML(state.folder || "Будет выбрана перед копированием")}</dd>
      <dt>Расположение</dt><dd>${state.folderMode === "dates" ? "По годам и месяцам" : "В одну папку"}</dd></dl>
    <p>Фото и видео останутся на iPhone.</p>
    <div class="dialog-actions">${closeDialogButton()}${button("folder", "Изменить назначение", { glyph: "folder", className: "outline" })}</div>`);
}
function showDetails() {
  const item = currentItem();
  if (!item) return;
  showDialog("Подробности файла", `<dl><dt>Дата</dt><dd>${dayText(item.day)}</dd>
    <dt>Состав</dt><dd>${item.resources.map(resource => escapeHTML(resource.name) + " · " + resource.size + " МБ").join("<br>")}</dd></dl>
    ${isUnavailable(item) ? "<p>Предпросмотр недоступен. Файл можно скопировать.</p>" : ""}
    <div class="dialog-actions">${closeDialogButton()}</div>`);
}
function scheduleTrustCheck() {
  clearTimeout(connectionTimer);
  connectionTimer = setTimeout(() => {
    if (state.screen === "trust") {
      announce("Повторная проверка: iPhone ожидает разрешения.");
      scheduleTrustCheck();
    }
  }, 3500);
}
function scheduleScan() {
  clearTimeout(scanTimer);
  if (!state.scan || state.scan.paused) return;
  scanTimer = setTimeout(() => {
    if (dragging || state.screen === "disconnected") {
      scheduleScan();
      return;
    }
    const saved = captureView(), { photos, videos } = getScanMedia();
    const scan = state.scan;
    scan.photos = Math.min(12000, scan.photos + 1400);
    if (scan.photos > 2000) scan.videos = Math.min(900, scan.videos + 160);
    state.items = photos.slice(0, scan.photos).concat(videos.slice(0, scan.videos));
    const done = scan.photos === 12000 && scan.videos === 900;
    if (done) state.scan = null;
    refreshData(saved);
    if (done) {
      announce("Поиск завершён. Найдено 12 000 фото и 900 видео.");
      if (scan.copyAfter) requestCopy();
    } else scheduleScan();
  }, 670);
}
function requestCopy(scope = "") {
  if (!connected() || !stats.objects || ["running", "paused", "disconnected"].includes(state.job?.status)) return;
  if (state.screen === "partial" && !scope) {
    showDialog("Поиск завершён частично", `<p>Некоторые файлы не удалось проверить. Можно скопировать найденные или повторить поиск.</p>
      <div class="dialog-actions">${button("retry-scan", "Повторить поиск")}${button("copy-available", "Копировать найденные", { className: "primary" })}</div>`);
    return;
  }
  if (state.scan && selection.rule && !scope) {
    showDialog("Поиск ещё идёт", `<p>Новые кадры подходят под правило выделения. Дождитесь окончания поиска или скопируйте только найденные сейчас.</p>
      <div class="dialog-actions">${closeDialogButton()}${button("copy-available", "Только найденные сейчас")}
        ${button("copy-after-scan", "После окончания поиска", { className: "primary" })}</div>`);
    return;
  }
  if (!state.folder) {
    showFolder(true, scope);
    return;
  }
  if (state.fault === "space") {
    showDialog("Для копирования нужно ещё 80 МБ", `<p>Проверьте свободное место или выберите другую папку.</p>
      <div class="dialog-actions">${closeDialogButton()}${button("recheck-space", "Повторить проверку", { className: "outline" })}
      ${button("folder", "Сменить папку", { className: "primary" })}</div>`);
    return;
  }
  const planItems = state.items.filter(item => selection.has(item)).sort(mediaOrder);
  const plan = planItems.flatMap(item => item.resources.map(resource => ({ item, ...resource })));
  const live = plan.find(file => file.item.type === "live" && file.key.endsWith("-1"));
  state.job = {
    plan, planItems, folder: state.folder, folderMode: state.folderMode, hidden: stats.hidden,
    completed: new Set(), skipped: new Set(), cursor: 0, status: "running",
    failKey: live?.key || plan[Math.min(8, plan.length) - 1]?.key,
    fault: state.fault, manualDuringScan: Boolean(state.scan && !selection.rule)
  };
  state.fault = null;
  selection.replace([]);
  closeDialog();
  updateSelection();
  paintJob();
  runJob();
}
function runJob() {
  clearInterval(jobTimer);
  const job = state.job;
  if (!job || job.status !== "running") return;
  const batchSize = Math.max(1, Math.ceil(job.plan.length / 100));
  jobTimer = setInterval(() => {
    for (let i = 0; i < batchSize; i++) {
      if (job.cursor === job.plan.length) break;
      const file = job.plan[job.cursor++];
      if (job.completed.has(file.key)) continue;
      if (job.fault === "partial" && file.key === job.failKey) job.skipped.add(file.key);
      else {
        job.completed.add(file.key);
        if (!history.has(job.folder)) history.set(job.folder, new Set());
        history.get(job.folder).add(file.key);
      }
      if (job.fault === "disconnect" && job.completed.size === 8 && job.cursor < job.plan.length) {
        clearInterval(jobTimer);
        job.fault = null;
        job.status = "disconnected";
        job.bookmark = captureView();
        state.screen = "disconnected";
        refreshData();
        announce("8 файлов сохранены. Подключите тот же iPhone, чтобы продолжить.");
        return;
      }
    }
    if (job.cursor === job.plan.length) {
      clearInterval(jobTimer);
      job.status = job.skipped.size ? "failed" : "done";
      const preserve = captureView();
      refreshData(preserve);
      announce(job.status === "done" ? "Скопировано " + filesText(job.completed.size) : "Копирование завершено частично.");
    } else paintJob();
  }, 95);
}
function paintJob() {
  const panel = $("#job"), job = state.job;
  panel.hidden = !job;
  if (!job) return;
  const done = job.completed.size, total = job.plan.length, status = job.status;
  panel.dataset.state = status;
  const count = job.planItems.length;
  const incomplete = job.plan.filter(file => job.skipped.has(file.key));
  const failedObjects = new Set(incomplete.map(file => file.item.id)).size;
  const reason = incomplete[0]?.item.type === "live" ? "Не удалось сохранить видео Live Photo." : "Не удалось сохранить файл.";
  const title = {
    running: "Скопировано " + number(done) + " из " + filesText(total),
    paused: "Пауза · " + number(done) + " из " + filesText(total),
    disconnected: filesText(done) + " сохранено. Подключите тот же iPhone, чтобы продолжить.",
    failed: "Скопировано " + objectsText(count - failedObjects) + " · " + reason,
    done: "Скопировано " + objectsText(count) + " · " + filesText(done),
    canceled: "Копирование отменено · сохранено " + filesText(done)
  }[status];
  const controls = status === "running" || status === "paused"
    ? button("job-pause", status === "paused" ? "Продолжить" : "Пауза") + button("job-cancel", "Отменить")
    : status === "disconnected"
      ? button("reconnect", "Подключить iPhone", { className: "outline" }) + button("job-cancel", "Отменить")
      : (status === "failed" ? button("job-retry", "Повторить", { className: "outline" }) : "") +
        (done ? button("job-open", "Открыть папку", { className: "outline", glyph: "folder" }) : "") +
        glyphButton("job-clear", "Свернуть результат", "down");
  const notes = (job.hidden ? "Включено вне фильтра: " + number(job.hidden) + ". " : "") +
    (job.manualDuringScan ? "Поиск продолжается. У отмеченных кадров могут найтись связанные файлы. " : "") +
    "Фото и видео останутся на iPhone.";
  updateRegion(panel, `<strong class="num">${title}</strong>
    ${status === "running" || status === "paused" ? `<progress value="${done}" max="${total}" aria-label="Скопировано файлов"></progress>` : ""}
    <span class="job-path muted" title="${escapeHTML(job.folder)}">${escapeHTML(job.folder)}</span>
    ${job.collapsed ? button("job-expand", "Результат") : `<div class="job-actions">${controls}</div>`}
    ${(status === "running" || status === "paused") && (job.hidden || job.manualDuringScan) ? `<span class="selection-note">${notes}</span>` : ""}`);
}
function reconnect() {
  const job = state.job;
  if (!job || job.status !== "disconnected") return;
  state.screen = "ready";
  job.status = "running";
  refreshData(job.bookmark);
  if (state.scan && !state.scan.paused) scheduleScan();
  runJob();
}
function showJobFolder() {
  const job = state.job;
  if (!job) return;
  const path = file => (job.folderMode === "dates" ? file.item.month.replace("-", "\\") + "\\" : "") + file.name;
  const saved = job.plan.filter(file => job.completed.has(file.key));
  showDialog("Папка назначения", `<p>${escapeHTML(job.folder)} · ${filesText(saved.length)} в демонстрации.</p>
    <ol class="paths">${saved.slice(0, 40).map(file => `<li>${escapeHTML(path(file))}</li>`).join("")}</ol>
    ${saved.length > 40 ? `<p>И ещё ${filesText(saved.length - 40)}.</p>` : ""}
    <div class="dialog-actions">${closeDialogButton()}</div>`);
}

function applyDrag() {
  if (!dragging?.active) return;
  const gesture = dragging, rect = gallery.getBoundingClientRect();
  const localX = Math.max(0, Math.min(gallery.clientWidth, gesture.x - rect.left));
  const localY = Math.max(0, Math.min(gallery.clientHeight, gesture.y - rect.top));
  const relativeY = gesture.y - rect.top;
  const edge = Math.min(42, gallery.clientHeight / 4);
  if (relativeY < edge) gallery.scrollTop -= Math.min(32, (edge - relativeY) * .34);
  if (relativeY > gallery.clientHeight - edge)
    gallery.scrollTop += Math.min(32, (relativeY - gallery.clientHeight + edge) * .34);
  const x1 = Math.min(gesture.startX, localX), x2 = Math.max(gesture.startX, localX);
  const endY = gallery.scrollTop + localY;
  const y1 = Math.min(gesture.startY, endY), y2 = Math.max(gesture.startY, endY);
  const overlay = $(".marquee"), main = $(".main").getBoundingClientRect();
  const clippedTop = Math.max(0, y1 - gallery.scrollTop);
  const clippedBottom = Math.min(gallery.clientHeight, y2 - gallery.scrollTop);
  Object.assign(overlay.style, {
    left: rect.left - main.left + x1 + "px", top: rect.top - main.top + clippedTop + "px",
    width: x2 - x1 + "px", height: Math.max(0, clippedBottom - clippedTop) + "px"
  });
  const hit = [];
  for (let i = rowAt(y1); i < rows.length && rows[i].top <= y2; i++) {
    for (const item of rows[i].items || []) {
      const x = positions.get(item.id);
      if (x + dimensions.tileWidth > x1 && x < x2) hit.push(item);
    }
  }
  const key = hit.map(item => item.id).join(",");
  if (key !== gesture.last) {
    gesture.last = key;
    if (gesture.additive) {
      selection.restore(gesture.selection);
      for (const item of hit) selection.set(item, !selection.has(item));
    } else selection.replace(hit.map(item => item.id));
    if (hit.length) {
      state.focus = hit.at(-1).id;
      state.anchor = hit[0].id;
    }
    updateSelection();
  }
  dragFrame = requestAnimationFrame(applyDrag);
}
function cancelDrag(restore = false) {
  cancelAnimationFrame(dragFrame);
  if (dragging?.active) {
    if (gallery.hasPointerCapture(dragging.pointer)) gallery.releasePointerCapture(dragging.pointer);
    $(".marquee").hidden = true;
    if (restore) {
      selection.restore(dragging.selection);
      state.focus = dragging.focus;
      state.anchor = dragging.anchor;
      updateSelection(true);
    }
  }
  dragging = null;
}
gallery.addEventListener("pointerdown", event => {
  if (event.button !== 0 || event.target.closest(".tile, button, input") || state.zoom === 0 && variant === 6) return;
  const rect = gallery.getBoundingClientRect();
  if (event.clientX - rect.left >= gallery.clientWidth) return;
  gallery.focus({ preventScroll: true });
  dragging = {
    pointer: event.pointerId, active: false, x: event.clientX, y: event.clientY,
    startX: event.clientX - rect.left, startY: event.clientY - rect.top + gallery.scrollTop,
    pointerX: event.clientX, pointerY: event.clientY, additive: event.ctrlKey || event.metaKey,
    selection: selection.snapshot(), focus: state.focus, anchor: state.anchor, last: null
  };
});
window.addEventListener("pointermove", event => {
  if (!dragging || dragging.pointer !== event.pointerId) return;
  dragging.x = event.clientX;
  dragging.y = event.clientY;
  if (!dragging.active && Math.hypot(event.clientX - dragging.pointerX, event.clientY - dragging.pointerY) > 5) {
    dragging.active = true;
    $(".marquee").hidden = false;
    gallery.setPointerCapture(event.pointerId);
    applyDrag();
  }
});
window.addEventListener("pointerup", event => {
  if (!dragging || dragging.pointer !== event.pointerId) return;
  if (dragging.active) {
    blockClick = true;
    setTimeout(() => { blockClick = false; }, 0);
    announce("Выбрано " + objectsText(stats.objects));
  }
  cancelDrag();
});
gallery.addEventListener("pointercancel", () => cancelDrag(true));
gallery.addEventListener("scroll", queuePaintRows, { passive: true });
gallery.addEventListener("focusin", () => { galleryFocused = true; paintTileSelection(); });
gallery.addEventListener("focusout", event => {
  if (!gallery.contains(event.relatedTarget)) {
    galleryFocused = false;
    paintTileSelection();
  }
});
gallery.addEventListener("wheel", event => {
  if (event.ctrlKey && event.deltaY !== 0) {
    event.preventDefault();
    zoomTo(state.zoom + (event.deltaY < 0 ? 1 : -1), event.clientX, event.clientY);
  }
}, { passive: false });
gallery.addEventListener("dblclick", event => {
  const tile = event.target.closest(".tile");
  if (!tile || event.target.closest("button")) return;
  const id = Number(tile.dataset.id);
  if (state.lastClick?.id === id && state.lastClick.snapshot) {
    selection.restore(state.lastClick.snapshot);
    state.anchor = state.lastClick.anchor;
  }
  state.lastClick = null;
  openReview(state.byId.get(id));
  updateSelection(true);
});
new ResizeObserver(() => {
  if (!gallery.hidden && gallery.clientWidth && gallery.clientWidth !== dimensions?.width) {
    const saved = captureView();
    buildRows();
    restoreView(saved);
    renderRows(true);
  }
}).observe(gallery);

function keyboardGallery(event) {
  if (event.target !== gallery && event.target !== review) return;
  const addon = event.ctrlKey || event.metaKey;
  const key = event.key, item = currentItem();
  if (addon && key.toLowerCase() === "a") {
    event.preventDefault();
    selectAll();
    return;
  }
  if ((key === " " || key === "Spacebar") && item) {
    event.preventDefault();
    selectItem(item, event, true);
    updateSelection(true);
    return;
  }
  if ((key === "+" || key === "=" || key === "-") && !state.review) {
    event.preventDefault();
    zoomTo(state.zoom + (key === "-" ? -1 : 1));
    return;
  }
  if (key === "Enter" && item && !state.review) {
    event.preventDefault();
    if (variant === 6 && state.zoom === 0) jumpMonth(item.month, true);
    else openReview(item);
    return;
  }
  const arrows = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -1, ArrowDown: 1, Home: -Infinity, End: Infinity };
  if (!(key in arrows) || !item) return;
  event.preventDefault();
  if (state.review) {
    reviewStep(arrows[key]);
    return;
  }
  let step = arrows[key];
  if (variant === 6 && state.zoom === 0) {
    const prev = state.months.findIndex(entry => entry.item.month === item.month);
    const next = state.months[Math.max(0, Math.min(state.months.length - 1, prev + step))]?.item;
    if (next) jumpMonth(next.month);
    return;
  }
  const index = state.indices.get(item.id) ?? 0;
  if (key === "ArrowUp" || key === "ArrowDown") {
    const row = idToRow.get(item.id);
    const direction = step;
    const column = row?.items.indexOf(item) ?? 0;
    let lookup = row ? rowAt(row.top) + direction : -1;
    while (lookup >= 0 && lookup < rows.length && !rows[lookup].items) lookup += direction;
    if (rows[lookup]?.items) {
      const neighbor = rows[lookup].items[Math.min(column, rows[lookup].items.length - 1)];
      step = state.indices.get(neighbor.id) - index;
    } else step = direction * (dimensions?.columns || 1);
  }
  const target = state.visible[Math.max(0, Math.min(state.visible.length - 1, index + step))];
  if (!target) return;
  if (event.shiftKey) {
    if (!state.indices.has(state.anchor)) state.anchor = item.id;
    selectItem(target, event);
    updateSelection(true);
  } else state.focus = target.id;
  state.lastClick = null;
  scrollToItem(target);
  paintTileSelection();
}
gallery.addEventListener("keydown", keyboardGallery);
review.addEventListener("keydown", keyboardGallery);
window.addEventListener("keydown", event => {
  if (event.key !== "Escape" || dialog.open || event.defaultPrevented) return;
  if (!$("#scenarios").hidden) { scenarioMenu(false, true); return; }
  if (dragging) { cancelDrag(true); return; }
  if (state.review && !review.hidden) {
    event.preventDefault();
    closeReview();
    return;
  }
  if (gallery.contains(document.activeElement)) {
    selection.replace([]);
    state.anchor = null;
    updateSelection(true);
  }
});
$("#period")?.addEventListener("change", event => {
  if (event.target.value) jumpMonth(event.target.value);
});
$("#zoom").addEventListener("input", event => zoomTo(Number(event.target.value)));
const rail = $("#rail");
rail.addEventListener("pointerdown", () => { railScrubbing = true; });
rail.addEventListener("input", () => {
  const entry = state.months[Number(rail.value)];
  if (entry) {
    showRail(entry.item.month);
    if (!railScrubbing) jumpMonth(entry.item.month);
  }
});
window.addEventListener("pointerup", () => {
  if (!railScrubbing) return;
  railScrubbing = false;
  jumpMonth(railMonth);
});
rail.addEventListener("pointercancel", () => { railScrubbing = false; showRail(lastTopMonth); });
dialog.addEventListener("submit", event => {
  if (event.target.id !== "folder-form") return;
  event.preventDefault();
  const form = event.target;
  const folder = form.elements.folder.value.trim().replaceAll("/", "\\");
  if (!/^[a-zA-Z]:\\[^<>:"|?*]*$/.test(folder)) {
    $("#folder-error").hidden = false;
    form.elements.folder.focus();
    return;
  }
  if (state.fault === "space" && state.folder && state.folder !== folder) state.fault = null;
  state.folder = folder;
  state.folderMode = form.elements.mode.value;
  closeDialog();
  refreshData(captureView());
  if (form.dataset.copy === "true") requestCopy(form.dataset.scope);
});

function scenarioMenu(open, focus = false, animate = false) {
  const menu = $("#scenarios");
  menu.hidden = !open;
  menu.classList.toggle("enter", open && animate);
  const trigger = $('[data-action="scenarios"]');
  trigger.setAttribute("aria-expanded", open);
  if (focus) (open ? menu.querySelector("button") : trigger).focus({ preventScroll: true });
}
function setFault(fault) {
  if (state.job?.status === "running" && fault === "disconnect" && state.job.completed.size < 8) state.job.fault = fault;
  else if (state.job?.status === "running" && fault === "partial") state.job.fault = fault;
  else if (!fault && state.job?.status === "running") state.job.fault = null;
  else state.fault = fault;
  if (fault && !stats.objects && connected() && !state.job) {
    if (state.items === baseMedia) selection.replace(compareIds);
    else selection.replace(state.visible.slice(0, 24).map(item => item.id));
    if (!state.folder) state.folder = pathDefault;
    updateSelection();
  }
  const labels = { disconnect: "Подготовлен обрыв после восьмого файла.", space: "Подготовлена ошибка свободного места.", partial: "Подготовлена ошибка одного файла." };
  announce(labels[fault] || "Имитация сбоя выключена.");
  if (fault) {
    const descriptions = {
      disconnect: "Запустите копирование. Связь прервётся после восьмого файла, если в задании есть файлы для продолжения.",
      space: "Когда вы начнёте копирование в текущую папку, появится предупреждение о свободном месте.",
      partial: "В задании один файл получит ошибку. Для Live Photo это будет его видео, если объект входит в выбор."
    };
    if (state.job?.status !== "running") showDialog("Сценарий готов", `<p>${descriptions[fault]}</p><div class="dialog-actions">${closeDialogButton()}</div>`);
  }
}
function findInGallery(item) {
  if (!item) return;
  if (!state.indices.has(item.id)) setFilter("all");
  state.focus = item.id;
  if (state.review) closeReview(true);
  else {
    scrollToItem(item);
    gallery.focus({ preventScroll: true });
    paintTileSelection();
  }
}
const actions = {
  reset: () => reset(), compare: () => reset("compare"),
  stress: () => reset("stress"), scan: () => reset("scan"),
  "no-phone": () => reset("no-phone"), trust: () => reset("trust"),
  access: () => reset("access"), empty: () => reset("empty"),
  missing: () => {
    if (!connected() || !state.items.length) reset("missing");
    else {
      state.noPreview = !state.noPreview;
      renderRows(true);
      if (state.review) paintReview();
      paintTray();
    }
  },
  "partial-scan": () => reset("partial-scan"),
  "retry-scan": () => {
    closeDialog();
    state.screen = "ready";
    state.items = baseMedia;
    refreshData(captureView());
    announce("Повторный поиск завершён.");
  },
  "scan-toggle": () => {
    state.scan.paused = !state.scan.paused;
    scheduleScan();
    paintBanner();
  },
  "simulate-connect": () => {
    state.screen = "trust";
    refreshData();
    scheduleTrustCheck();
  },
  "trust-ok": () => {
    state.screen = "ready";
    clearTimeout(connectionTimer);
    refreshData();
  },
  "apple-devices": () => showDialog("Apple Devices", `<p>На Windows это действие откроет страницу Apple Devices. В макете установка имитируется.</p>
    <div class="dialog-actions">${closeDialogButton()}${button("mock-install", "Имитировать установку", { className: "primary" })}</div>`),
  "mock-install": () => { closeDialog(); actions["simulate-connect"](); },
  "about-photos": () => showDialog("Почему видны не все фото?", `<p>При оптимизации хранилища часть оригиналов может находиться в iCloud.
    Проверьте настройки «Фото» на iPhone. Загрузка оригиналов может занять время и потребовать свободное место.</p>
    <div class="dialog-actions">${closeDialogButton()}</div>`),
  details: showDetails,
  "select-all": selectAll,
  clear: () => {
    selection.replace([]);
    state.anchor = null;
    updateSelection(true);
    if (collated()) (state.review ? review : gallery).focus({ preventScroll: true });
  },
  "hidden-selection": () => showDialog("Выделение вне фильтра", `<p>Сейчас скрыто ${objectsText(stats.hidden)}. Они включены в копирование.</p>
    <div class="dialog-actions">${closeDialogButton()}${button("only-visible", "Оставить только видимые", { className: "primary" })}</div>`),
  "only-visible": () => {
    selection.replace(state.visible.filter(item => selection.has(item)).map(item => item.id));
    closeDialog();
    updateSelection(true);
  },
  "zoom-out": () => zoomTo(state.zoom - 1),
  "zoom-in": () => zoomTo(state.zoom + 1),
  "view-mode": () => state.review ? closeReview(true) : openReview(currentItem()),
  "review-prev": () => reviewStep(-1),
  "review-next": () => reviewStep(1),
  "review-mark": () => { selectItem(currentItem(), {}, true); updateSelection(true); },
  "close-review": () => closeReview(),
  sidebar: () => { state.sideOpen = !state.sideOpen; refreshData(captureView()); },
  rail: () => { state.railOpen = !state.railOpen; refreshData(captureView()); },
  "rail-jump": () => jumpMonth(railMonth),
  tray: () => { state.trayOpen = !state.trayOpen; refreshData(captureView()); },
  "more-chosen": () => showDialog("Отобранные кадры", `<p>Отмечено ${objectsText(stats.objects)}.</p>
    <ol class="paths">${state.items.filter(item => selection.has(item)).sort(mediaOrder).slice(144, 264).map(item =>
      `<li>${button("goto-" + item.id, itemName(item))}${button("remove-" + item.id, "Убрать")}</li>`).join("")}</ol>
    <div class="dialog-actions">${closeDialogButton()}</div>`),
  folder: () => showFolder(),
  "folder-default": () => { $("#folder-form").elements.folder.value = pathDefault; },
  summary: showSummary,
  "dialog-close": closeDialog,
  copy: () => requestCopy(),
  "copy-found": () => {
    if (!stats.objects) selectAll();
    requestCopy("found");
  },
  "copy-available": () => requestCopy("found"),
  "copy-after-scan": () => {
    state.scan.copyAfter = true;
    state.scan.paused = false;
    closeDialog();
    paintBanner();
    scheduleScan();
  },
  "fault-disconnect": () => setFault("disconnect"),
  "fault-space": () => setFault("space"),
  "fault-partial": () => setFault("partial"),
  "fault-clear": () => setFault(null),
  "recheck-space": () => {
    state.fault = null;
    showDialog("Места достаточно", `<p>Проверка пройдена в демонстрации.</p>
      <div class="dialog-actions">${closeDialogButton()}${button("copy-available", "Скопировать", { className: "primary" })}</div>`);
  },
  reconnect,
  "job-pause": () => {
    const job = state.job;
    job.status = job.status === "running" ? "paused" : "running";
    if (job.status === "paused") clearInterval(jobTimer);
    else runJob();
    paintJob();
  },
  "job-cancel": () => {
    clearInterval(jobTimer);
    state.job.status = "canceled";
    paintJob();
  },
  "job-retry": () => {
    const job = state.job;
    job.status = "running";
    job.cursor = 0;
    job.fault = null;
    job.skipped.clear();
    paintJob();
    runJob();
  },
  "job-clear": () => { state.job.collapsed = true; paintJob(); },
  "job-expand": () => { state.job.collapsed = false; paintJob(); },
  "job-open": showJobFolder,
  minimize: () => {
    const minimized = app.classList.toggle("minimized");
    const control = $('[data-action="minimize"]');
    control.innerHTML = icon(minimized ? "max" : "minus");
    control.setAttribute("aria-label", minimized ? "Развернуть окно макета" : "Свернуть окно макета");
  },
  "restore-window": () => { app.classList.remove("minimized"); app.classList.toggle("restored"); },
  "close-window": () => { if (window.opener) window.close(); else location.href = "layouts.html"; }
};
app.addEventListener("click", event => {
  const control = event.target.closest("[data-action]");
  if (control) {
    const action = control.dataset.action;
    if (action === "scenarios") {
      scenarioMenu($("#scenarios").hidden, true, event.detail > 0);
      return;
    }
    if ($("#scenarios").contains(control)) scenarioMenu(false, true);
    if (!action.startsWith("mark-")) state.lastClick = null;
    if (Object.hasOwn(actions, action)) { actions[action](); return; }
    if (action.startsWith("theme-")) {
      const mode = action.slice(6);
      if (mode === "auto") delete document.documentElement.dataset.theme;
      else document.documentElement.dataset.theme = mode;
      document.querySelectorAll('[data-action^="theme-"]').forEach(node => node.setAttribute("aria-pressed", node === control));
    } else if (action.startsWith("filter-")) setFilter(action.slice(7));
    else if (action.startsWith("year-toggle-")) {
      const year = action.slice(12);
      if (state.expandedYears.has(year)) state.expandedYears.delete(year);
      else state.expandedYears.add(year);
      paintLibrary();
    } else if (action.startsWith("month-")) jumpMonth(action.slice(6));
    else if (action.startsWith("open-month-")) jumpMonth(action.slice(11), true);
    else if (action.startsWith("select-day-") || action.startsWith("select-month-")) {
      toggleGroup(action.slice(action.startsWith("select-day-") ? 11 : 13));
    } else if (action.startsWith("day-")) {
      const day = action.slice(4), preserve = captureView();
      if (state.collapsedDays.has(day)) state.collapsedDays.delete(day);
      else state.collapsedDays.add(day);
      buildRows();
      restoreView(preserve);
      renderRows(true);
    } else {
      const id = Number(action.split("-").at(-1)), item = state.byId.get(id);
      if (!item) return;
      if (action.startsWith("mark-")) {
        state.lastClick = null;
        selectItem(item, event, true);
        gallery.focus({ preventScroll: true });
        updateSelection(true);
      } else if (action.startsWith("review-to-")) {
        state.focus = id;
        paintReview();
        review.focus({ preventScroll: true });
      } else if (action.startsWith("goto-")) {
        closeDialog();
        findInGallery(item);
      } else if (action.startsWith("remove-") || action.startsWith("include-")) {
        selection.set(item, action.startsWith("include-"));
        updateSelection(true);
        if (openDialogContent === "Отобранные кадры") actions["more-chosen"]();
      }
    }
    return;
  }
  if (!gallery.contains(event.target) || blockClick) return;
  const tile = event.target.closest(".tile");
  if (!tile) return;
  gallery.focus({ preventScroll: true });
  const id = Number(tile.dataset.id), item = state.byId.get(id);
  if (event.detail > 1 && state.lastClick?.id === id) return;
  state.lastClick = {
    id, anchor: state.anchor,
    snapshot: selection.has(item) && !event.ctrlKey && !event.metaKey && !event.shiftKey ? selection.snapshot() : null
  };
  selectItem(item, event);
  updateSelection(true);
});
window.addEventListener("pointerdown", event => {
  if (event.target.closest("#scenarios, [data-action='scenarios']")) return;
  if (!$("#scenarios").hidden) scenarioMenu(false);
});
reset(defaultCompare ? "compare" : "reset");
