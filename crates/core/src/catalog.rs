use luciveho_protocol::{Asset, Day, Filter, Kind, Resource, Select, SelectionSummary, Tile, View};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
struct Selection {
    rule: Option<Rule>,
    includes: HashSet<String>,
    excludes: HashSet<String>,
    anchor: Option<String>,
}

struct Rule {
    kind: Option<Kind>,
    copied: HashSet<String>,
}

fn matches_kind(filter: Option<Kind>, kind: Kind) -> bool {
    filter.map_or(kind != Kind::Sidecar, |wanted| wanted == kind)
}

impl Selection {
    fn has(&self, id: &str, kind: Kind) -> bool {
        self.includes.contains(id)
            || (!self.excludes.contains(id)
                && self
                    .rule
                    .as_ref()
                    .is_some_and(|rule| matches_kind(rule.kind, kind) && !rule.copied.contains(id)))
    }

    fn set(&mut self, id: String, yes: bool) {
        if yes {
            self.excludes.remove(&id);
            self.includes.insert(id);
        } else {
            self.includes.remove(&id);
            if self.rule.is_some() {
                self.excludes.insert(id);
            }
        }
    }
}

struct Entry {
    asset: Asset,
    resources: Vec<Resource>,
    known: u64,
}

struct Query {
    id: u32,
    revision: u32,
    filter: Filter,
    order: Vec<String>,
    positions: HashMap<String, u32>,
    days: Vec<Day>,
}

#[derive(Default)]
pub struct Catalog {
    entries: HashMap<String, Entry>,
    seen: HashSet<String>,
    copied: HashSet<String>,
    query: Option<Query>,
    selection: Selection,
    previous_click: Option<Selection>,
    revision: u32,
    selection_revision: u32,
    next_view: u32,
}

fn day(date: &Option<String>) -> Option<&str> {
    date.as_deref().and_then(|text| text.get(..10))
}

impl Catalog {
    pub fn count(&self) -> u32 {
        self.entries.len() as u32
    }

    pub fn revision(&self) -> u32 {
        self.revision
    }

    pub fn insert(&mut self, batch: Vec<Resource>) {
        let mut changed = false;
        let mut selection_changed = false;
        for resource in batch {
            if !self.seen.insert(resource.id.clone()) {
                continue;
            }
            changed = true;
            let id = resource.group.as_ref().unwrap_or(&resource.id).clone();
            let was_selected = self
                .entries
                .get(&id)
                .is_some_and(|entry| self.selection.has(&id, entry.asset.kind));
            let entry = self.entries.entry(id.clone()).or_insert_with(|| Entry {
                asset: Asset {
                    id,
                    name: resource.name.clone(),
                    kind: resource.kind,
                    date: resource.captured.clone(),
                    date_source: resource.date_source.clone(),
                    files: 0,
                    bytes: String::new(),
                    unknown: 0,
                    aspect: None,
                    duration: None,
                },
                resources: Vec::new(),
                known: 0,
            });
            if entry.resources.is_empty()
                || (resource.kind == Kind::Photo && entry.asset.kind != Kind::Photo)
            {
                entry.asset.kind = resource.kind;
                entry.asset.name = resource.name.clone();
                entry.asset.date = resource.captured.clone();
                entry.asset.date_source = resource.date_source.clone();
                entry.asset.duration = resource.duration;
                entry.asset.aspect = resource
                    .width
                    .zip(resource.height)
                    .filter(|&(_, height)| height > 0)
                    .map(|(width, height)| f64::from(width) / f64::from(height));
            }
            entry.asset.files += 1;
            entry.asset.unknown += u32::from(resource.bytes.is_none());
            entry.known = entry
                .known
                .saturating_add(resource.bytes.unwrap_or_default());
            entry.asset.bytes = entry.known.to_string();
            entry.resources.push(resource);
            selection_changed |=
                was_selected || self.selection.has(&entry.asset.id, entry.asset.kind);
        }
        if changed {
            self.revision += 1;
        }
        if selection_changed {
            self.selection_revision += 1;
        }
    }

    pub fn set_copied(&mut self, copied: HashSet<String>) {
        if copied != self.copied {
            self.copied = copied;
            self.revision += 1;
        }
    }

    pub fn query(&mut self, filter: Filter) -> View {
        let reuse = self.query.as_ref().is_some_and(|view| {
            view.revision == self.revision
                && view.filter.kind == filter.kind
                && view.filter.new_only == filter.new_only
        });
        if !reuse {
            let mut rows: Vec<&Entry> = self
                .entries
                .values()
                .filter(|entry| {
                    matches_kind(filter.kind, entry.asset.kind)
                        && (!filter.new_only || !self.copied.contains(&entry.asset.id))
                })
                .collect();
            rows.sort_unstable_by(|a, b| {
                b.asset
                    .date
                    .cmp(&a.asset.date)
                    .then_with(|| a.asset.name.cmp(&b.asset.name))
                    .then_with(|| a.asset.id.cmp(&b.asset.id))
            });
            let mut days: Vec<Day> = Vec::new();
            for (index, row) in rows.iter().enumerate() {
                let current = day(&row.asset.date);
                if let Some(last) = days
                    .last_mut()
                    .filter(|last| last.date.as_deref() == current)
                {
                    last.count += 1;
                } else {
                    days.push(Day {
                        date: current.map(str::to_owned),
                        start: index as u32,
                        count: 1,
                    });
                }
            }
            let order: Vec<String> = rows.into_iter().map(|row| row.asset.id.clone()).collect();
            let positions = order
                .iter()
                .enumerate()
                .map(|(i, id)| (id.clone(), i as u32))
                .collect();
            self.next_view += 1;
            self.query = Some(Query {
                id: self.next_view,
                revision: self.revision,
                filter,
                order,
                positions,
                days,
            });
        }
        let query = self.query.as_ref().unwrap();
        View {
            id: query.id,
            revision: query.revision,
            count: query.order.len() as u32,
            days: query.days.clone(),
            selection: self.summary(),
        }
    }

    pub fn page(
        &self,
        id: u32,
        revision: u32,
        start: u32,
        count: u32,
    ) -> Result<Vec<Tile>, &'static str> {
        let view = self.view(id, revision)?;
        Ok(view
            .order
            .iter()
            .skip(start as usize)
            .take(count.min(300) as usize)
            .map(|id| {
                let asset = self.entries[id].asset.clone();
                Tile {
                    selected: self.selection.has(id, asset.kind),
                    asset,
                }
            })
            .collect())
    }

    pub fn position(&self, id: &str) -> Option<u32> {
        self.query.as_ref()?.positions.get(id).copied()
    }

    pub fn preview_resource(&self, id: &str) -> Option<Resource> {
        let entry = self.entries.get(id)?;
        entry
            .resources
            .iter()
            .find(|r| r.kind == entry.asset.kind)
            .cloned()
    }

    fn view(&self, id: u32, revision: u32) -> Result<&Query, &'static str> {
        self.query
            .as_ref()
            .filter(|view| view.id == id && view.revision == revision)
            .ok_or("Порядок медиатеки изменился")
    }

    pub fn select(
        &mut self,
        action: Select,
        id: u32,
        revision: u32,
    ) -> Result<SelectionSummary, &'static str> {
        self.view(id, revision)?;
        let view = self.query.as_ref().unwrap();
        if !matches!(action, Select::One { .. } | Select::Restore) {
            self.previous_click = None;
        }
        match action {
            Select::One { id } => {
                if !view.positions.contains_key(&id) {
                    return Err("Кадр отсутствует");
                }
                let already_selected = self.selection.has(&id, self.entries[&id].asset.kind);
                let next = Selection {
                    anchor: Some(id.clone()),
                    includes: HashSet::from([id]),
                    ..Selection::default()
                };
                let old = std::mem::replace(&mut self.selection, next);
                self.previous_click = already_selected.then_some(old);
            }
            Select::Toggle { id } => {
                if !view.positions.contains_key(&id) {
                    return Err("Кадр отсутствует");
                }
                let selected = self.selection.has(&id, self.entries[&id].asset.kind);
                self.selection.set(id.clone(), !selected);
                self.selection.anchor = Some(id);
            }
            Select::Range { id, add } => {
                let &end = view.positions.get(&id).ok_or("Кадр отсутствует")?;
                let anchor = self
                    .selection
                    .anchor
                    .as_ref()
                    .filter(|anchor| view.positions.contains_key(*anchor))
                    .cloned()
                    .unwrap_or(id);
                let start = view.positions[&anchor];
                if !add {
                    self.selection = Selection::default();
                }
                self.selection.anchor = Some(anchor);
                for key in &view.order[start.min(end) as usize..=start.max(end) as usize] {
                    self.selection.set(key.clone(), true);
                }
            }
            Select::All => {
                self.selection = Selection {
                    rule: Some(Rule {
                        kind: view.filter.kind,
                        copied: if view.filter.new_only {
                            self.copied.clone()
                        } else {
                            HashSet::new()
                        },
                    }),
                    ..Selection::default()
                };
            }
            Select::Day { date } => {
                if let Some(group) = view.days.iter().find(|group| group.date == date) {
                    self.set_group(group.start, group.count);
                }
            }
            Select::Month { month } => {
                let start = view
                    .days
                    .iter()
                    .find(|group| {
                        group
                            .date
                            .as_ref()
                            .is_some_and(|date| date.starts_with(&month))
                    })
                    .map(|group| group.start);
                let count = view
                    .days
                    .iter()
                    .filter(|group| {
                        group
                            .date
                            .as_ref()
                            .is_some_and(|date| date.starts_with(&month))
                    })
                    .map(|group| group.count)
                    .sum();
                if let Some(start) = start {
                    self.set_group(start, count);
                }
            }
            Select::Box { ids, toggle } => {
                if !toggle {
                    self.selection = Selection::default();
                }
                let ids: HashSet<_> = ids
                    .into_iter()
                    .filter(|id| view.positions.contains_key(id))
                    .collect();
                for id in ids {
                    let yes = !toggle || !self.selection.has(&id, self.entries[&id].asset.kind);
                    self.selection.set(id, yes);
                }
            }
            Select::Restore => {
                if let Some(previous) = self.previous_click.take() {
                    self.selection = previous;
                }
            }
            Select::Clear => self.selection = Selection::default(),
            Select::Visible => {
                self.selection = Selection {
                    includes: view
                        .order
                        .iter()
                        .filter(|id| self.selection.has(id, self.entries[*id].asset.kind))
                        .cloned()
                        .collect(),
                    ..Selection::default()
                };
            }
        }
        self.selection_revision += 1;
        Ok(self.summary())
    }

    fn set_group(&mut self, start: u32, count: u32) {
        let view = self.query.as_ref().unwrap();
        let group = &view.order[start as usize..(start + count) as usize];
        let select = group
            .iter()
            .any(|id| !self.selection.has(id, self.entries[id].asset.kind));
        for id in group {
            self.selection.set(id.clone(), select);
        }
    }

    pub fn summary(&self) -> SelectionSummary {
        let mut summary = SelectionSummary {
            revision: self.selection_revision,
            tracks_new: self.selection.rule.is_some(),
            ..SelectionSummary::default()
        };
        let mut bytes = 0u64;
        let mut samples = Vec::new();
        if self.selection.rule.is_none() {
            for id in &self.selection.includes {
                let Some(entry) = self.entries.get(id) else {
                    continue;
                };
                self.accumulate(id, entry, &mut summary, &mut bytes, &mut samples);
            }
        } else {
            for (id, entry) in &self.entries {
                if self.selection.has(id, entry.asset.kind) {
                    self.accumulate(id, entry, &mut summary, &mut bytes, &mut samples);
                }
            }
        }
        samples.sort_unstable();
        summary.samples = samples.into_iter().map(|(_, id)| id.clone()).collect();
        summary.bytes = bytes.to_string();
        summary
    }

    fn accumulate<'a>(
        &'a self,
        id: &'a String,
        entry: &Entry,
        summary: &mut SelectionSummary,
        bytes: &mut u64,
        samples: &mut Vec<(u32, &'a String)>,
    ) {
        summary.count += 1;
        summary.files += entry.asset.files;
        summary.unknown += entry.asset.unknown;
        *bytes = bytes.saturating_add(entry.known);
        match self
            .query
            .as_ref()
            .and_then(|q| q.positions.get(id).copied())
        {
            Some(position) if samples.len() < 3 => samples.push((position, id)),
            Some(position) => {
                let (index, &(last, _)) = samples
                    .iter()
                    .enumerate()
                    .max_by_key(|(_, sample)| sample.0)
                    .unwrap();
                if position < last {
                    samples[index] = (position, id);
                }
            }
            None => summary.hidden += 1,
        }
    }

    pub fn tracks_new_batches(&self) -> bool {
        self.selection.rule.is_some()
    }

    pub fn selected_resources(&self) -> Vec<(String, Vec<Resource>)> {
        let mut groups: Vec<_> = self
            .entries
            .iter()
            .filter(|(id, entry)| self.selection.has(id, entry.asset.kind))
            .map(|(id, entry)| (id.clone(), entry.resources.clone()))
            .collect();
        groups.sort_by(|(a, _), (b, _)| a.cmp(b));
        groups
    }

    pub fn resources(&self) -> impl Iterator<Item = (&str, &[Resource])> {
        self.entries
            .iter()
            .map(|(id, entry)| (id.as_str(), entry.resources.as_slice()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn resource(index: u32, kind: Kind) -> Resource {
        Resource {
            id: format!("r{index}"),
            name: format!("IMG_{index:05}"),
            persistent_id: None,
            kind,
            captured: (index % 10 != 0).then(|| {
                if index < 800 {
                    "2025-03-16"
                } else {
                    "2026-03-17"
                }
                .into()
            }),
            date_source: None,
            bytes: Some(12),
            group: None,
            width: None,
            height: None,
            duration: None,
        }
    }

    #[test]
    fn scan_changes_selection_revision_only_when_selected_resources_change() {
        let mut catalog = Catalog::default();
        let photo = resource(1, Kind::Photo);
        catalog.insert(vec![photo.clone()]);
        let view = catalog.query(Filter::default());
        let selection = catalog
            .select(
                Select::One {
                    id: photo.id.clone(),
                },
                view.id,
                view.revision,
            )
            .unwrap();

        catalog.insert(vec![resource(2, Kind::Photo)]);
        assert_eq!(catalog.summary().revision, selection.revision);
        assert!(catalog.revision() > view.revision);

        let mut linked = resource(3, Kind::Video);
        linked.group = Some(photo.id);
        catalog.insert(vec![linked]);
        assert_eq!(catalog.summary().files, 2);
        assert!(catalog.summary().revision > selection.revision);

        let view = catalog.query(Filter::default());
        let selection = catalog.select(Select::All, view.id, view.revision).unwrap();
        catalog.insert(vec![resource(4, Kind::Photo)]);
        assert!(catalog.summary().revision > selection.revision);
        assert_eq!(catalog.summary().files, selection.files + 1);
    }
    #[test]
    fn unrelated_sidecars_require_explicit_selection() {
        let photo = resource(1, Kind::Photo);
        let unlinked = resource(2, Kind::Sidecar);
        let mut linked = resource(3, Kind::Sidecar);
        linked.group = Some(photo.id.clone());
        let mut catalog = Catalog::default();
        catalog.insert(vec![photo, unlinked, linked]);
        let gallery = catalog.query(Filter::default());
        let gallery_selection = catalog
            .select(Select::All, gallery.id, gallery.revision)
            .unwrap();
        assert_eq!(
            (
                gallery.count,
                gallery_selection.count,
                gallery_selection.files
            ),
            (1, 1, 2)
        );
        let sidecars = catalog.query(Filter {
            kind: Some(Kind::Sidecar),
            new_only: false,
        });
        assert_eq!((sidecars.count, sidecars.selection.hidden), (1, 1));
    }

    #[test]
    fn all_tracks_original_filter_and_exclusions_across_batches() {
        let mut c = Catalog::default();
        c.insert(
            (0..800)
                .map(|i| resource(i, Kind::Photo))
                .chain([resource(12_000, Kind::Video)])
                .collect(),
        );
        let view = c.query(Filter {
            kind: Some(Kind::Photo),
            new_only: false,
        });
        c.select(Select::All, view.id, view.revision).unwrap();
        for id in ["r3", "r4"] {
            c.select(Select::Toggle { id: id.into() }, view.id, view.revision)
                .unwrap();
        }
        let video = c.query(Filter {
            kind: Some(Kind::Video),
            new_only: false,
        });
        c.select(
            Select::Toggle {
                id: "r12000".into(),
            },
            video.id,
            video.revision,
        )
        .unwrap();
        c.insert(
            (800..12_000)
                .map(|i| resource(i, Kind::Photo))
                .chain((12_001..12_900).map(|i| resource(i, Kind::Video)))
                .collect(),
        );
        let video = c.query(Filter {
            kind: Some(Kind::Video),
            new_only: false,
        });
        assert_eq!(
            (video.selection.count, video.selection.hidden),
            (11_999, 11_998)
        );
    }
    #[test]
    fn hundred_thousand_late_dates_unknown_dates_and_ranges() {
        let mut c = Catalog::default();
        c.insert((0..700).map(|i| resource(i, Kind::Photo)).collect());
        let first = c.query(Filter::default());
        let top = c.page(first.id, first.revision, 0, 1).unwrap()[0]
            .asset
            .id
            .clone();
        c.select(Select::One { id: top.clone() }, first.id, first.revision)
            .unwrap();
        c.select(
            Select::Range {
                id: "r4".into(),
                add: false,
            },
            first.id,
            first.revision,
        )
        .unwrap();
        let range = c.summary().count;
        c.insert((700..100_000).map(|i| resource(i, Kind::Photo)).collect());
        let all = c.query(Filter::default());
        assert_eq!(all.count, 100_000);
        assert!(all.days.last().unwrap().date.is_none());
        assert!(c.position(&top).unwrap() > 80_000);
        assert_eq!(c.summary().count, range);
        assert_eq!(
            c.select(Select::All, all.id, all.revision).unwrap().count,
            100_000
        );
    }
}
