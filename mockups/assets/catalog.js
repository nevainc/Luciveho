"use strict";

const formatNumber = new Intl.NumberFormat("ru-RU");
const number = value => formatNumber.format(value);
const dayFormat = new Intl.DateTimeFormat("ru-RU", { day: "numeric", month: "long", year: "numeric" });
const monthFormat = new Intl.DateTimeFormat("ru-RU", { month: "long", year: "numeric" });
const dateOf = day => new Date(day + "T12:00:00");
const dayText = day => dayFormat.format(dateOf(day)).replace(/ г\.$/, "");
const monthText = month => {
  const title = monthFormat.format(dateOf(month + "-01")).replace(/ г\.$/, "");
  return title[0].toUpperCase() + title.slice(1);
};
const plural = (value, one, few, many) => {
  const last = value % 10, lastTwo = value % 100;
  if (lastTwo >= 11 && lastTwo <= 14) return many;
  return last === 1 ? one : last >= 2 && last <= 4 ? few : many;
};
const objectsText = value => number(value) + " " + plural(value, "объект", "объекта", "объектов");
const filesText = value => number(value) + " " + plural(value, "файл", "файла", "файлов");
const photosText = value => number(value) + " " + plural(value, "фото", "фото", "фото");
const pathDefault = "D:\\Фото\\Отпуск";
const escapeHTML = value => String(value).replace(/[&<>"']/g, char => ({
  "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;"
})[char]);

function mediaItem(id, image, day, type = "photo") {
  const name = "IMG_" + String(4800 + id).padStart(4, "0");
  const isScreen = String(image).startsWith("s");
  const extension = type === "video" ? "MOV" : isScreen ? "PNG" : "HEIC";
  const resources = [{ key: id + "-0", name: name + "." + extension, size: type === "video" ? 40 : 6 }];
  if (type === "live") resources.push({ key: id + "-1", name: name + ".MOV", size: 8 });
  return { id, image, day, month: day.slice(0, 7), type, resources, duration: id === 4 ? "0:34" : "0:18" };
}
const baseMedia = demoDays.flatMap(([day, images]) => images.map(image => ({ day, image })))
  .map(({ day, image }, id) => mediaItem(id, image, day, id === 4 || id === 34 || id === 61 || id === 101 ? "video" : id === 8 ? "live" : "photo"));
const compareIds = [0, 1, 3, 4, 6, 8, 9, 12, 14, 16, 18, 19, 21, 24, 27, 30, 35, 38, 42, 52, 65, 81, 85, 100];

function sampleMedia(count, type, startId, initial = []) {
  const start = Date.UTC(2025, 9, 19);
  const iterationDays = 995;
  const samples = [];
  for (let i = initial.length; i < count; i++) {
    const source = baseMedia[(i * 17 + Math.floor(i / 11)) % baseMedia.length];
    const offset = Math.floor((i - initial.length) * iterationDays / Math.max(1, count - initial.length));
    const day = new Date(start - offset * 86400000).toISOString().slice(0, 10);
    samples.push(mediaItem(startId + i, source.image, day, type));
  }
  return initial.concat(samples);
}
let stressMedia;
let scanMedia;
function getStressMedia() {
  stressMedia ??= sampleMedia(29900, "photo", 1000, baseMedia)
    .concat(sampleMedia(100, "video", 50000));
  return stressMedia;
}
function getScanMedia() {
  if (!scanMedia) {
    const originals = baseMedia.filter(item => item.type !== "video")
      .map(item => mediaItem(item.id, item.image, item.day));
    scanMedia = {
      photos: sampleMedia(12000, "photo", 1000, originals),
      videos: sampleMedia(900, "video", 50000)
    };
  }
  return scanMedia;
}
function mediaOrder(a, b) {
  return b.day.localeCompare(a.day) || a.id - b.id;
}
function matches(item, rule, history) {
  if (rule.filter === "photos") return item.type !== "video";
  if (rule.filter === "videos") return item.type === "video";
  if (rule.filter === "new") return !item.resources.every(resource => history.get(rule.folder)?.has(resource.key));
  return true;
}
class Selection {
  constructor(history) {
    this.history = history;
    this.replace([]);
  }
  replace(ids) {
    this.rule = null;
    this.added = new Set(ids);
    this.excluded = new Set();
  }
  selectAll(rule) {
    this.replace([]);
    this.rule = { ...rule };
  }
  has(item) {
    return this.added.has(item.id) || Boolean(this.rule && matches(item, this.rule, this.history) && !this.excluded.has(item.id));
  }
  set(item, selected) {
    const matchesRule = this.rule && matches(item, this.rule, this.history);
    if (selected) {
      this.excluded.delete(item.id);
      if (!matchesRule) this.added.add(item.id);
    } else {
      this.added.delete(item.id);
      if (matchesRule) this.excluded.add(item.id);
    }
  }
  snapshot() {
    return { rule: this.rule, added: new Set(this.added), excluded: new Set(this.excluded) };
  }
  restore(snapshot) {
    this.rule = snapshot.rule;
    this.added = new Set(snapshot.added);
    this.excluded = new Set(snapshot.excluded);
  }
  stats(items, visible) {
    const result = { objects: 0, hidden: 0, files: 0, size: 0 };
    for (const item of items) {
      if (!this.has(item)) continue;
      result.objects++;
      if (!visible.has(item.id)) result.hidden++;
      result.files += item.resources.length;
      for (const file of item.resources) result.size += file.size;
    }
    return result;
  }
}
