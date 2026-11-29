use crate::dab::{Dab, DabBatch};

struct Stroke {
    start: usize,
    dabs: Vec<Dab>,
}

pub struct StrokeHistory {
    done: Vec<Stroke>,
    undone: Vec<Stroke>,
}

impl StrokeHistory {
    pub fn new() -> Self {
        Self {
            done: Vec::new(),
            undone: Vec::new(),
        }
    }

    pub fn record(&mut self, start: usize, end: usize, batch: &DabBatch) {
        if end > start {
            self.done.push(Stroke {
                start,
                dabs: batch.range(start, end),
            });
            self.undone.clear();
        }
    }

    pub fn undo(&mut self, batch: &mut DabBatch) -> bool {
        let Some(stroke) = self.done.pop() else {
            return false;
        };
        batch.truncate(stroke.start);
        self.undone.push(stroke);
        true
    }

    pub fn redo(&mut self, batch: &mut DabBatch) -> bool {
        let Some(stroke) = self.undone.pop() else {
            return false;
        };
        let start = batch.len();
        batch.append_existing(&stroke.dabs);
        self.done.push(Stroke {
            start,
            dabs: stroke.dabs,
        });
        true
    }

    pub fn len(&self) -> usize {
        self.done.len()
    }

    pub fn redo_len(&self) -> usize {
        self.undone.len()
    }
}

impl Default for StrokeHistory {
    fn default() -> Self {
        Self::new()
    }
}
