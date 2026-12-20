//! One frozen prefix and at most one live request per local comparison.
//! Only an explicit selection promotes an answer to a completed history row.
use super::*;
use mata_shared::{Candidate, Selection};
use serde_json::Value;
pub(super) struct Batch {
    pub turn: i64,
    port: u16,
    body: Value,
    pub items: Vec<Candidate>,
    current: usize,
    started: Instant,
}
impl Batch {
    pub fn new(
        db: &Db,
        turn: i64,
        port: u16,
        mut body: Value,
        models: Vec<String>,
    ) -> Result<Self> {
        if let Some(fields) = body.as_object_mut() {
            fields.remove("chat_template_kwargs");
        }
        let result = Self {
            turn,
            port,
            body,
            items: models
                .into_iter()
                .map(|model| Candidate {
                    model,
                    status: "Queued".into(),
                    ..Default::default()
                })
                .collect(),
            current: 0,
            started: Instant::now(),
        };
        db.sql(&format!(
            "INSERT INTO comparisons(turn,port,body,variants) VALUES({turn},{port},{},{})",
            q(&result.body.to_string()),
            q(&result.encode()?)
        ))?;
        Ok(result)
    }
    fn restore(db: &Db, turn: i64) -> Result<Self> {
        let rows = db.sql(&format!(
            "SELECT port,body,variants FROM comparisons WHERE turn={turn} AND choice=-1"
        ))?;
        let row = rows
            .first()
            .ok_or("This comparison has already been resolved")?;
        let mut group = Self {
            turn,
            port: port(&row[0])?,
            body: serde_json::from_str(&row[1]).map_err(|_| "Missing comparison input")?,
            items: serde_json::from_str(&row[2]).map_err(|_| "Missing answers")?,
            current: 0,
            started: Instant::now(),
        };
        for item in &mut group.items {
            if matches!(item.status.as_str(), "Running" | "Queued") {
                item.status = "Interrupted".into()
            }
        }
        Ok(group)
    }
    fn encode(&self) -> Result<String> {
        serde_json::to_string(&self.items).map_err(|_| "Cannot save local answers".into())
    }
    pub fn persist(&self, db: &Db) -> Result<()> {
        db.sql(&format!(
            "UPDATE comparisons SET variants={} WHERE turn={}",
            q(&self.encode()?),
            self.turn
        ))?;
        Ok(())
    }
    pub fn update(&mut self, text: &str) {
        let c = &mut self.items[self.current];
        c.answer = text.into();
        c.elapsed = self.started.elapsed().as_millis() as u64;
    }
    pub fn stop_queue(&mut self) {
        for c in &mut self.items {
            if c.status == "Queued" {
                c.status = "Stopped".into()
            }
        }
    }
}
impl Engine {
    pub(super) fn validate_models(&self, endpoint: &str, models: &[String]) -> Result<()> {
        if !self.view.connected || endpoint != self.view.port || !(2..=4).contains(&models.len()) {
            return Err("Connect and choose two to four local models.".into());
        }
        let mut ids = std::collections::HashSet::new();
        for name in models {
            let model = self
                .view
                .available
                .iter()
                .find(|m| &m.request == name)
                .ok_or("Refresh available models")?;
            if !ids.insert(&model.id) {
                return Err("Choose distinct models. Aliases share one model.".into());
            }
            if !matches!(model.status.as_str(), "loaded" | "available") {
                return Err("Load both models on the server before comparing.".into());
            }
        }
        Ok(())
    }
    pub(super) fn start_candidate(&mut self, mut group: Batch, index: usize) -> Result<()> {
        group.current = index;
        let item = group.items.get_mut(index).ok_or("No such answer")?;
        item.status = "Running".into();
        item.answer.clear();
        item.elapsed = 0;
        let mut body = group.body.clone();
        body["model"] = json!(item.model);
        if item.model == "mata-local" {
            body["chat_template_kwargs"] = json!({"enable_thinking":false})
        }
        let request = match Request::start(group.port, Some(body)) {
            Ok(req) => req,
            Err(error) => {
                item.status = error;
                group.stop_queue();
                group.persist(&self.db)?;
                self.db.sql(&format!(
                    "UPDATE turns SET state='Comparison interrupted' WHERE id={}",
                    group.turn
                ))?;
                return self.refresh();
            }
        };
        group.started = Instant::now();
        group.persist(&self.db)?;
        self.view.status = format!("Comparing {} of {}", index + 1, group.items.len());
        self.active = Some(Active {
            turn: Some(Turn(group.turn)),
            request,
            answer: String::new(),
            last: Instant::now(),
        });
        self.comparison = Some(group);
        self.refresh()
    }
    pub(super) fn finish_candidate(&mut self, state: &str) -> Result<()> {
        let mut group = self.comparison.take().ok_or("Comparison closed")?;
        if let Some(active) = self.active.take() {
            group.update(&active.answer);
        }
        group.items[group.current].status = state.into();
        group.persist(&self.db)?;
        if let Some(next) = group.items.iter().position(|c| c.status == "Queued") {
            return self.start_candidate(group, next);
        }
        self.db.sql(&format!(
            "UPDATE turns SET state='Comparison' WHERE id={}",
            group.turn
        ))?;
        self.view.status = "Complete".into();
        self.refresh()
    }
    pub(super) fn candidate(&mut self, turn: i64, index: usize, op: Selection) -> Result<()> {
        let latest = self.db.sql(&format!(
            "SELECT id FROM turns WHERE thread={} ORDER BY id DESC LIMIT 1",
            self.view.thread.0
        ))?;
        if !latest.first().is_some_and(|r| r[0] == turn.to_string()) {
            return Err("Select an answer before adding another turn.".into());
        }
        if matches!(op, Selection::Stop) {
            let group = self
                .comparison
                .as_mut()
                .filter(|c| c.turn == turn)
                .ok_or("No active comparison")?;
            if index == group.current {
                return self.finish_candidate("Stopped");
            }
            let c = group
                .items
                .get_mut(index)
                .filter(|i| i.status == "Queued")
                .ok_or("Answer already finished")?;
            c.status = "Stopped".into();
            group.persist(&self.db)?;
            return self.refresh();
        }
        if self.active.is_some() || self.checks.run.is_some() {
            return Err("Wait for the remaining answer or stop it first.".into());
        }
        let group = Batch::restore(&self.db, turn)?;
        let answer = group.items.get(index).ok_or("No such answer")?;
        match op {
            Selection::Retry => {
                if group.port.to_string() != self.view.port
                    || !self.view.connected
                    || !self.view.models.contains(&answer.model)
                {
                    return Err("Reconnect the original server and model before retrying.".into());
                }
                self.start_candidate(group, index)
            }
            Selection::Choose if answer.status == "Complete" => {
                self.db.sql(&format!("BEGIN; UPDATE comparisons SET choice={index} WHERE turn={turn}; UPDATE turns SET state='Complete',answer={},model={} WHERE id={turn}; COMMIT",q(&answer.answer),q(&answer.model)))?;
                self.view.status = "Selected answer included in future context".into();
                self.refresh()
            }
            _ => Err("Choose a completed answer.".into()),
        }
    }
}
