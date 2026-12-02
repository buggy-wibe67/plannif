//! # edt-store
//!
//! Sauvegarde locale des projets dans une base SQLite. Seule la couche applicative
//! (`edt-app`) l'utilise : l'interface n'accède jamais directement à SQLite.
//!
//! Le schéma est versionné par `PRAGMA user_version` et migré au démarrage par
//! la liste ordonnée [`MIGRATIONS`]. Ne jamais modifier une migration publiée :
//! ajouter une nouvelle entrée.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use edt_core::model::*;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

/// Migrations du schéma, appliquées dans l'ordre. L'indice + 1 est la version atteinte.
pub const MIGRATIONS: &[&str] = &[
    // Version 1 : schéma initial.
    r#"
    CREATE TABLE projects (
        id TEXT PRIMARY KEY,
        name TEXT NOT NULL,
        school_year TEXT NOT NULL,
        format_version INTEGER NOT NULL,
        next_id INTEGER NOT NULL,
        settings_json TEXT NOT NULL,
        status TEXT NOT NULL DEFAULT 'incomplete',
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL
    );
    CREATE TABLE subjects (
        project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        id INTEGER NOT NULL,
        position INTEGER NOT NULL,
        name TEXT NOT NULL,
        short_name TEXT NOT NULL,
        color TEXT NOT NULL,
        durations_json TEXT NOT NULL,
        PRIMARY KEY (project_id, id)
    );
    CREATE TABLE subject_volumes (
        project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        subject_id INTEGER NOT NULL,
        level TEXT NOT NULL,
        minutes INTEGER NOT NULL,
        PRIMARY KEY (project_id, subject_id, level)
    );
    CREATE TABLE classes (
        project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        id INTEGER NOT NULL,
        position INTEGER NOT NULL,
        name TEXT NOT NULL,
        level TEXT NOT NULL,
        PRIMARY KEY (project_id, id)
    );
    CREATE TABLE class_overrides (
        project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        class_id INTEGER NOT NULL,
        subject_id INTEGER NOT NULL,
        minutes INTEGER NOT NULL,
        PRIMARY KEY (project_id, class_id, subject_id)
    );
    CREATE TABLE lessons (
        project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        id INTEGER NOT NULL,
        class_id INTEGER NOT NULL,
        subject_id INTEGER NOT NULL,
        day INTEGER NOT NULL,
        start_min INTEGER NOT NULL,
        duration_min INTEGER NOT NULL,
        weeks TEXT NOT NULL CHECK (weeks IN ('both', 'even', 'odd')),
        locked INTEGER NOT NULL DEFAULT 0,
        PRIMARY KEY (project_id, id)
    );
    CREATE INDEX lessons_by_class ON lessons(project_id, class_id);
    "#,
    // Version 2 : professeurs (V2). Les projets V1 n'en ont aucun.
    r#"
    CREATE TABLE teachers (
        project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        id INTEGER NOT NULL,
        position INTEGER NOT NULL,
        name TEXT NOT NULL,
        short_name TEXT NOT NULL,
        subjects_json TEXT NOT NULL,
        service_target INTEGER,
        unavailable_json TEXT NOT NULL,
        PRIMARY KEY (project_id, id)
    );
    "#,
    // Version 3 : affectations des enseignements (classe, matière) -> professeur.
    r#"
    CREATE TABLE class_assignments (
        project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        class_id INTEGER NOT NULL,
        subject_id INTEGER NOT NULL,
        teacher_id INTEGER NOT NULL,
        PRIMARY KEY (project_id, class_id, subject_id)
    );
    "#,
    // Version 4 : salles (V2.2), effectif des classes, salles des cours, besoins en salles.
    r#"
    CREATE TABLE rooms (
        project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        id INTEGER NOT NULL,
        position INTEGER NOT NULL,
        name TEXT NOT NULL,
        short_name TEXT NOT NULL,
        kind TEXT NOT NULL,
        capacity INTEGER,
        active INTEGER NOT NULL DEFAULT 1,
        unavailable_json TEXT NOT NULL,
        PRIMARY KEY (project_id, id)
    );
    ALTER TABLE lessons ADD COLUMN room_id INTEGER;
    ALTER TABLE lessons ADD COLUMN room_fixed INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE classes ADD COLUMN headcount INTEGER;
    ALTER TABLE classes ADD COLUMN allowed_rooms_json TEXT NOT NULL DEFAULT '{}';
    ALTER TABLE subjects ADD COLUMN room_kinds_json TEXT NOT NULL DEFAULT '[]';
    "#,
    // Version 5 : salle attitrée (préférence) des professeurs.
    r#"
    ALTER TABLE teachers ADD COLUMN home_room INTEGER;
    "#,
    // Version 6 : populations élémentaires, groupes, alignements (V2.3) ; public et
    // alignement des cours. Les anciens cours restent des cours de classe entière.
    r#"
    CREATE TABLE populations (
        project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        id INTEGER NOT NULL,
        position INTEGER NOT NULL,
        class_id INTEGER NOT NULL,
        name TEXT NOT NULL,
        headcount INTEGER,
        PRIMARY KEY (project_id, id)
    );
    CREATE TABLE student_groups (
        project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        id INTEGER NOT NULL,
        position INTEGER NOT NULL,
        name TEXT NOT NULL,
        short_name TEXT NOT NULL,
        populations_json TEXT NOT NULL,
        teachings_json TEXT NOT NULL,
        PRIMARY KEY (project_id, id)
    );
    CREATE TABLE alignments (
        project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        id INTEGER NOT NULL,
        position INTEGER NOT NULL,
        name TEXT NOT NULL,
        members_json TEXT NOT NULL,
        duration_min INTEGER NOT NULL,
        weeks TEXT NOT NULL,
        sessions INTEGER NOT NULL,
        PRIMARY KEY (project_id, id)
    );
    ALTER TABLE lessons ADD COLUMN group_id INTEGER;
    ALTER TABLE lessons ADD COLUMN align_id INTEGER;
    "#,
    // Version 7 : parcours simplifié — affectations fixées des classes, souhaits de
    // répartition par niveau des professeurs (la plage de service est dans les
    // paramètres JSON du projet).
    r#"
    ALTER TABLE classes ADD COLUMN fixed_assignments_json TEXT NOT NULL DEFAULT '[]';
    ALTER TABLE teachers ADD COLUMN level_wishes_json TEXT NOT NULL DEFAULT '{}';
    "#,
    // Version 8 : règles particulières des enseignements (semaines, organisation des
    // séances, créneaux autorisés, horaire fixé).
    r#"
    CREATE TABLE teaching_rules (
        project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        position INTEGER NOT NULL,
        rule_json TEXT NOT NULL,
        PRIMARY KEY (project_id, position)
    );
    "#,
];

#[derive(Serialize, Deserialize, Default)]
struct UnavailableJson {
    even: Vec<SlotPos>,
    odd: Vec<SlotPos>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoreError(pub String);

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for StoreError {}

impl From<rusqlite::Error> for StoreError {
    fn from(e: rusqlite::Error) -> Self {
        StoreError(format!("Erreur de la base de données : {e}"))
    }
}

impl From<serde_json::Error> for StoreError {
    fn from(e: serde_json::Error) -> Self {
        StoreError(format!("Données enregistrées illisibles : {e}"))
    }
}

pub type Result<T> = std::result::Result<T, StoreError>;

/// Résumé d'un projet pour l'écran « Projets ».
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectSummary {
    pub id: String,
    pub name: String,
    pub school_year: String,
    /// État du planning lors du dernier enregistrement : complete / incomplete / invalid.
    pub status: String,
    pub class_count: u32,
    pub lesson_count: u32,
    pub updated_at: i64,
}

pub fn now_secs() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn weeks_str(w: WeekPattern) -> &'static str {
    match w {
        WeekPattern::Both => "both",
        WeekPattern::Even => "even",
        WeekPattern::Odd => "odd",
    }
}

fn weeks_from(s: &str) -> Result<WeekPattern> {
    match s {
        "both" => Ok(WeekPattern::Both),
        "even" => Ok(WeekPattern::Even),
        "odd" => Ok(WeekPattern::Odd),
        _ => Err(StoreError(format!("Occurrence inconnue : {s}"))),
    }
}

fn level_from(s: &str) -> Result<Level> {
    Level::from_label(s).ok_or_else(|| StoreError(format!("Niveau inconnu : {s}")))
}

pub struct Store {
    conn: Connection,
}

impl Store {
    /// Ouvre (ou crée) la base et applique les migrations manquantes.
    pub fn open(path: &Path) -> Result<Store> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)
                .map_err(|e| StoreError(format!("Impossible de créer le dossier de données {} : {e}", dir.display())))?;
        }
        let conn = Connection::open(path)?;
        Store::init(conn)
    }

    pub fn open_in_memory() -> Result<Store> {
        Store::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Store> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "journal_mode", "WAL").ok();
        let mut store = Store { conn };
        store.migrate()?;
        Ok(store)
    }

    pub fn schema_version(&self) -> Result<u32> {
        Ok(self.conn.query_row("PRAGMA user_version", [], |r| r.get::<_, u32>(0))?)
    }

    fn migrate(&mut self) -> Result<()> {
        let current = self.schema_version()? as usize;
        if current > MIGRATIONS.len() {
            return Err(StoreError(format!(
                "La base de données a été créée par une version plus récente de l'application (schéma {current}, pris en charge : {}).",
                MIGRATIONS.len()
            )));
        }
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(current) {
            let tx = self.conn.transaction()?;
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", (i + 1) as u32)?;
            tx.commit()?;
        }
        Ok(())
    }

    pub fn list(&self) -> Result<Vec<ProjectSummary>> {
        let mut stmt = self.conn.prepare(
            "SELECT p.id, p.name, p.school_year, p.status, p.updated_at,
                    (SELECT COUNT(*) FROM classes c WHERE c.project_id = p.id),
                    (SELECT COUNT(*) FROM lessons l WHERE l.project_id = p.id)
             FROM projects p ORDER BY p.updated_at DESC, p.name",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(ProjectSummary {
                id: r.get(0)?,
                name: r.get(1)?,
                school_year: r.get(2)?,
                status: r.get(3)?,
                updated_at: r.get(4)?,
                class_count: r.get(5)?,
                lesson_count: r.get(6)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn exists(&self, id: &str) -> Result<bool> {
        Ok(self.conn.query_row("SELECT 1 FROM projects WHERE id = ?1", [id], |_| Ok(())).optional()?.is_some())
    }

    /// Enregistre le projet complet (remplace la version précédente) dans une transaction.
    pub fn save(&mut self, p: &Project, status: &str) -> Result<()> {
        let now = now_secs();
        let tx = self.conn.transaction()?;
        let created: Option<i64> = tx.query_row("SELECT created_at FROM projects WHERE id = ?1", [&p.id], |r| r.get(0)).optional()?;
        tx.execute("DELETE FROM projects WHERE id = ?1", [&p.id])?;
        tx.execute(
            "INSERT INTO projects (id, name, school_year, format_version, next_id, settings_json, status, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                p.id,
                p.name,
                p.school_year,
                edt_core::format::FORMAT_VERSION,
                p.next_id,
                serde_json::to_string(&p.settings)?,
                status,
                created.unwrap_or(now),
                now
            ],
        )?;
        {
            let mut ins_subject = tx.prepare(
                "INSERT INTO subjects (project_id, id, position, name, short_name, color, durations_json, room_kinds_json) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            )?;
            let mut ins_volume =
                tx.prepare("INSERT INTO subject_volumes (project_id, subject_id, level, minutes) VALUES (?1, ?2, ?3, ?4)")?;
            for (pos, s) in p.subjects.iter().enumerate() {
                ins_subject.execute(params![
                    p.id,
                    s.id,
                    pos as u32,
                    s.name,
                    s.short_name,
                    s.color,
                    serde_json::to_string(&s.durations)?,
                    serde_json::to_string(&s.room_kinds)?
                ])?;
                for (lvl, m) in &s.volumes {
                    ins_volume.execute(params![p.id, s.id, lvl.label(), m])?;
                }
            }
            let mut ins_class = tx.prepare(
                "INSERT INTO classes (project_id, id, position, name, level, headcount, allowed_rooms_json, fixed_assignments_json) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            )?;
            let mut ins_override =
                tx.prepare("INSERT INTO class_overrides (project_id, class_id, subject_id, minutes) VALUES (?1, ?2, ?3, ?4)")?;
            for (pos, c) in p.classes.iter().enumerate() {
                ins_class.execute(params![
                    p.id,
                    c.id,
                    pos as u32,
                    c.name,
                    c.level.label(),
                    c.headcount,
                    serde_json::to_string(&c.allowed_rooms)?,
                    serde_json::to_string(&c.fixed_assignments)?
                ])?;
                for (sid, m) in &c.overrides {
                    ins_override.execute(params![p.id, c.id, sid, m])?;
                }
            }
            let mut ins_lesson = tx.prepare(
                "INSERT INTO lessons (project_id, id, class_id, subject_id, day, start_min, duration_min, weeks, locked, room_id, room_fixed, group_id, align_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            )?;
            for l in &p.lessons {
                ins_lesson.execute(params![
                    p.id,
                    l.id,
                    l.class_id,
                    l.subject_id,
                    l.day,
                    l.start,
                    l.duration,
                    weeks_str(l.weeks),
                    l.locked,
                    l.room_id,
                    l.room_fixed,
                    l.group_id,
                    l.align_id
                ])?;
            }
            let mut ins_pop = tx
                .prepare("INSERT INTO populations (project_id, id, position, class_id, name, headcount) VALUES (?1, ?2, ?3, ?4, ?5, ?6)")?;
            for (pos, x) in p.populations.iter().enumerate() {
                ins_pop.execute(params![p.id, x.id, pos as u32, x.class_id, x.name, x.headcount])?;
            }
            let mut ins_group = tx.prepare(
                "INSERT INTO student_groups (project_id, id, position, name, short_name, populations_json, teachings_json) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )?;
            for (pos, g) in p.groups.iter().enumerate() {
                ins_group.execute(params![
                    p.id,
                    g.id,
                    pos as u32,
                    g.name,
                    g.short_name,
                    serde_json::to_string(&g.population_ids)?,
                    serde_json::to_string(&g.teachings)?
                ])?;
            }
            let mut ins_rule = tx.prepare("INSERT INTO teaching_rules (project_id, position, rule_json) VALUES (?1, ?2, ?3)")?;
            for (pos, r) in p.teaching_rules.iter().enumerate() {
                ins_rule.execute(params![p.id, pos as u32, serde_json::to_string(r)?])?;
            }
            let mut ins_align = tx.prepare(
                "INSERT INTO alignments (project_id, id, position, name, members_json, duration_min, weeks, sessions) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            )?;
            for (pos, a) in p.alignments.iter().enumerate() {
                ins_align.execute(params![
                    p.id,
                    a.id,
                    pos as u32,
                    a.name,
                    serde_json::to_string(&a.members)?,
                    a.duration,
                    weeks_str(a.weeks),
                    a.sessions
                ])?;
            }
            let mut ins_teacher = tx.prepare(
                "INSERT INTO teachers (project_id, id, position, name, short_name, subjects_json, service_target, unavailable_json, home_room, level_wishes_json)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            )?;
            let mut ins_assignment =
                tx.prepare("INSERT INTO class_assignments (project_id, class_id, subject_id, teacher_id) VALUES (?1, ?2, ?3, ?4)")?;
            for c in &p.classes {
                for (sid, tid) in &c.assignments {
                    ins_assignment.execute(params![p.id, c.id, sid, tid])?;
                }
            }
            let mut ins_room = tx.prepare(
                "INSERT INTO rooms (project_id, id, position, name, short_name, kind, capacity, active, unavailable_json)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            )?;
            for (pos, r) in p.rooms.iter().enumerate() {
                let unavailable = UnavailableJson { even: r.unavailable_even.clone(), odd: r.unavailable_odd.clone() };
                ins_room.execute(params![
                    p.id,
                    r.id,
                    pos as u32,
                    r.name,
                    r.short_name,
                    serde_json::to_string(&r.kind)?,
                    r.capacity,
                    r.active,
                    serde_json::to_string(&unavailable)?
                ])?;
            }
            for (pos, t) in p.teachers.iter().enumerate() {
                let unavailable = UnavailableJson { even: t.unavailable_even.clone(), odd: t.unavailable_odd.clone() };
                ins_teacher.execute(params![
                    p.id,
                    t.id,
                    pos as u32,
                    t.name,
                    t.short_name,
                    serde_json::to_string(&t.subject_ids)?,
                    t.service_target,
                    serde_json::to_string(&unavailable)?,
                    t.home_room,
                    serde_json::to_string(&t.level_wishes)?
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn load(&self, id: &str) -> Result<Project> {
        let head = self
            .conn
            .query_row("SELECT name, school_year, next_id, settings_json FROM projects WHERE id = ?1", [id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, u32>(2)?, r.get::<_, String>(3)?))
            })
            .optional()?
            .ok_or_else(|| StoreError("Projet introuvable dans la base locale.".into()))?;
        let settings: Settings = serde_json::from_str(&head.3)?;

        let mut volumes: BTreeMap<u32, BTreeMap<Level, u32>> = BTreeMap::new();
        {
            let mut stmt = self.conn.prepare("SELECT subject_id, level, minutes FROM subject_volumes WHERE project_id = ?1")?;
            let rows = stmt.query_map([id], |r| Ok((r.get::<_, u32>(0)?, r.get::<_, String>(1)?, r.get::<_, u32>(2)?)))?;
            for row in rows {
                let (sid, lvl, m) = row?;
                volumes.entry(sid).or_default().insert(level_from(&lvl)?, m);
            }
        }
        let mut subjects = vec![];
        {
            let mut stmt = self.conn.prepare(
                "SELECT id, name, short_name, color, durations_json, room_kinds_json FROM subjects WHERE project_id = ?1 ORDER BY position",
            )?;
            let rows = stmt.query_map([id], |r| {
                Ok((
                    r.get::<_, u32>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                ))
            })?;
            for row in rows {
                let (sid, name, short_name, color, durations, kinds) = row?;
                subjects.push(Subject {
                    id: sid,
                    name,
                    short_name,
                    color,
                    volumes: volumes.remove(&sid).unwrap_or_default(),
                    durations: serde_json::from_str(&durations)?,
                    room_kinds: serde_json::from_str(&kinds)?,
                });
            }
        }
        let mut overrides: BTreeMap<u32, BTreeMap<u32, u32>> = BTreeMap::new();
        {
            let mut stmt = self.conn.prepare("SELECT class_id, subject_id, minutes FROM class_overrides WHERE project_id = ?1")?;
            let rows = stmt.query_map([id], |r| Ok((r.get::<_, u32>(0)?, r.get::<_, u32>(1)?, r.get::<_, u32>(2)?)))?;
            for row in rows {
                let (cid, sid, m) = row?;
                overrides.entry(cid).or_default().insert(sid, m);
            }
        }
        let mut assignments: BTreeMap<u32, BTreeMap<u32, u32>> = BTreeMap::new();
        {
            let mut stmt = self.conn.prepare("SELECT class_id, subject_id, teacher_id FROM class_assignments WHERE project_id = ?1")?;
            let rows = stmt.query_map([id], |r| Ok((r.get::<_, u32>(0)?, r.get::<_, u32>(1)?, r.get::<_, u32>(2)?)))?;
            for row in rows {
                let (cid, sid, tid) = row?;
                assignments.entry(cid).or_default().insert(sid, tid);
            }
        }
        let mut classes = vec![];
        {
            let mut stmt = self
                .conn
                .prepare("SELECT id, name, level, headcount, allowed_rooms_json, fixed_assignments_json FROM classes WHERE project_id = ?1 ORDER BY position")?;
            let rows = stmt.query_map([id], |r| {
                Ok((
                    r.get::<_, u32>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Option<u32>>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                ))
            })?;
            for row in rows {
                let (cid, name, level, headcount, allowed, fixed) = row?;
                classes.push(Class {
                    id: cid,
                    name,
                    level: level_from(&level)?,
                    overrides: overrides.remove(&cid).unwrap_or_default(),
                    assignments: assignments.remove(&cid).unwrap_or_default(),
                    headcount,
                    allowed_rooms: serde_json::from_str(&allowed)?,
                    fixed_assignments: serde_json::from_str(&fixed)?,
                });
            }
        }
        let mut lessons = vec![];
        {
            let mut stmt = self.conn.prepare(
                "SELECT id, class_id, subject_id, day, start_min, duration_min, weeks, locked, room_id, room_fixed, group_id, align_id FROM lessons WHERE project_id = ?1 ORDER BY class_id, day, start_min, id",
            )?;
            let rows = stmt.query_map([id], |r| {
                Ok((
                    r.get::<_, u32>(0)?,
                    r.get::<_, u32>(1)?,
                    r.get::<_, u32>(2)?,
                    r.get::<_, u8>(3)?,
                    r.get::<_, u32>(4)?,
                    r.get::<_, u32>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, bool>(7)?,
                    r.get::<_, Option<u32>>(8)?,
                    r.get::<_, bool>(9)?,
                    r.get::<_, Option<u32>>(10)?,
                    r.get::<_, Option<u32>>(11)?,
                ))
            })?;
            for row in rows {
                let (lid, class_id, subject_id, day, start, duration, weeks, locked, room_id, room_fixed, group_id, align_id) = row?;
                lessons.push(Lesson {
                    id: lid,
                    class_id,
                    subject_id,
                    day,
                    start,
                    duration,
                    weeks: weeks_from(&weeks)?,
                    locked,
                    room_id,
                    room_fixed,
                    group_id,
                    align_id,
                });
            }
        }
        let mut populations = vec![];
        {
            let mut stmt =
                self.conn.prepare("SELECT id, class_id, name, headcount FROM populations WHERE project_id = ?1 ORDER BY position")?;
            let rows =
                stmt.query_map([id], |r| Ok(Population { id: r.get(0)?, class_id: r.get(1)?, name: r.get(2)?, headcount: r.get(3)? }))?;
            for row in rows {
                populations.push(row?);
            }
        }
        let mut groups = vec![];
        {
            let mut stmt = self.conn.prepare(
                "SELECT id, name, short_name, populations_json, teachings_json FROM student_groups WHERE project_id = ?1 ORDER BY position",
            )?;
            let rows = stmt.query_map([id], |r| {
                Ok((r.get::<_, u32>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?))
            })?;
            for row in rows {
                let (gid, name, short_name, pops, teachings) = row?;
                groups.push(Group {
                    id: gid,
                    name,
                    short_name,
                    population_ids: serde_json::from_str(&pops)?,
                    teachings: serde_json::from_str(&teachings)?,
                });
            }
        }
        let mut teaching_rules = vec![];
        {
            let mut stmt = self.conn.prepare("SELECT rule_json FROM teaching_rules WHERE project_id = ?1 ORDER BY position")?;
            let rows = stmt.query_map([id], |r| r.get::<_, String>(0))?;
            for row in rows {
                teaching_rules.push(serde_json::from_str(&row?)?);
            }
        }
        let mut alignments = vec![];
        {
            let mut stmt = self.conn.prepare(
                "SELECT id, name, members_json, duration_min, weeks, sessions FROM alignments WHERE project_id = ?1 ORDER BY position",
            )?;
            let rows = stmt.query_map([id], |r| {
                Ok((
                    r.get::<_, u32>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, u32>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, u32>(5)?,
                ))
            })?;
            for row in rows {
                let (aid, name, members, duration, weeks, sessions) = row?;
                alignments.push(Alignment {
                    id: aid,
                    name,
                    members: serde_json::from_str(&members)?,
                    duration,
                    weeks: weeks_from(&weeks)?,
                    sessions,
                });
            }
        }
        let mut teachers = vec![];
        {
            let mut stmt = self.conn.prepare(
                "SELECT id, name, short_name, subjects_json, service_target, unavailable_json, home_room, level_wishes_json FROM teachers WHERE project_id = ?1 ORDER BY position",
            )?;
            let rows = stmt.query_map([id], |r| {
                Ok((
                    r.get::<_, u32>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, Option<u32>>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, Option<u32>>(6)?,
                    r.get::<_, String>(7)?,
                ))
            })?;
            for row in rows {
                let (tid, name, short_name, subjects, target, unavailable, home_room, wishes) = row?;
                let u: UnavailableJson = serde_json::from_str(&unavailable)?;
                teachers.push(Teacher {
                    id: tid,
                    name,
                    short_name,
                    subject_ids: serde_json::from_str(&subjects)?,
                    service_target: target,
                    unavailable_even: u.even,
                    unavailable_odd: u.odd,
                    home_room,
                    level_wishes: serde_json::from_str(&wishes)?,
                });
            }
        }
        let mut rooms = vec![];
        {
            let mut stmt = self.conn.prepare(
                "SELECT id, name, short_name, kind, capacity, active, unavailable_json FROM rooms WHERE project_id = ?1 ORDER BY position",
            )?;
            let rows = stmt.query_map([id], |r| {
                Ok((
                    r.get::<_, u32>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, Option<u32>>(4)?,
                    r.get::<_, bool>(5)?,
                    r.get::<_, String>(6)?,
                ))
            })?;
            for row in rows {
                let (rid, name, short_name, kind, capacity, active, unavailable) = row?;
                let u: UnavailableJson = serde_json::from_str(&unavailable)?;
                rooms.push(Room {
                    id: rid,
                    name,
                    short_name,
                    kind: serde_json::from_str(&kind)?,
                    capacity,
                    active,
                    unavailable_even: u.even,
                    unavailable_odd: u.odd,
                });
            }
        }
        let mut p = Project {
            id: id.to_string(),
            name: head.0,
            school_year: head.1,
            settings,
            subjects,
            classes,
            lessons,
            teachers,
            rooms,
            populations,
            groups,
            alignments,
            teaching_rules,
            next_id: head.2,
        };
        p.normalize_next_id();
        Ok(p)
    }

    pub fn delete(&mut self, id: &str) -> Result<()> {
        let n = self.conn.execute("DELETE FROM projects WHERE id = ?1", [id])?;
        if n == 0 {
            return Err(StoreError("Projet introuvable dans la base locale.".into()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use edt_core::defaults::{demo_input, new_project};
    use edt_core::ops::{self, LessonDraft};

    fn sample() -> Project {
        let mut p = new_project("p1".into(), &demo_input());
        let c = p.classes[0].id;
        let fr = p.subjects[0].id;
        ops::add_lesson(
            &mut p,
            &LessonDraft {
                class_id: c,
                subject_id: fr,
                day: 0,
                start: 600,
                duration: 90,
                weeks: WeekPattern::Both,
                locked: true,
                room_id: None,
                room_fixed: false,
                group_id: None,
            },
        )
        .unwrap();
        ops::add_lesson(
            &mut p,
            &LessonDraft {
                class_id: c,
                subject_id: fr,
                day: 1,
                start: 480,
                duration: 60,
                weeks: WeekPattern::Odd,
                locked: false,
                room_id: None,
                room_fixed: false,
                group_id: None,
            },
        )
        .unwrap();
        ops::set_class_override(&mut p, c, fr, Some(300)).unwrap();
        let salle = ops::upsert_room(
            &mut p,
            edt_core::model::Room {
                id: 0,
                name: "Salle 12".into(),
                short_name: "S12".into(),
                kind: edt_core::model::RoomKind::Ordinary,
                capacity: Some(30),
                active: true,
                unavailable_even: vec![],
                unavailable_odd: vec![],
            },
        )
        .unwrap();
        ops::upsert_teacher(
            &mut p,
            Teacher {
                id: 0,
                name: "Mme Martin".into(),
                short_name: "MAR".into(),
                subject_ids: vec![fr],
                service_target: Some(18 * 60),
                unavailable_even: vec![SlotPos { day: 2, start: 480 }],
                unavailable_odd: vec![SlotPos { day: 2, start: 480 }, SlotPos { day: 4, start: 960 }],
                home_room: Some(salle),
                level_wishes: Default::default(),
            },
        )
        .unwrap();
        let tid = p.teachers[0].id;
        ops::set_assignment(&mut p, c, fr, Some(tid)).unwrap_err(); // cours verrouillé de FRA en 6A
        let c2 = p.classes[1].id;
        ops::set_assignment(&mut p, c2, fr, Some(tid)).unwrap();
        p
    }

    #[test]
    fn parcours_simplifie_aller_retour() {
        // Affectations fixées, souhaits par niveau, plage de service, salles personnelles.
        let mut store = Store::open_in_memory().unwrap();
        let (mut p, _) = edt_core::staffing::simple_project("s1".into(), "Simple", "2026-2027", [2, 0, 2, 0]).unwrap();
        let c = p.classes[0].id;
        let fra = p.subjects.iter().find(|s| s.short_name == "FRA").unwrap().id;
        edt_core::staffing::set_assignment_fixed(&mut p, c, fra, true).unwrap();
        let t = p.teachers[0].id;
        let mut w = std::collections::BTreeMap::new();
        w.insert(Level::Sixieme, 1);
        p.teachers.iter_mut().find(|x| x.id == t).unwrap().level_wishes = w;
        p.settings.staffing.max_weekly = 20 * 60;
        store.save(&p, "incomplete").unwrap();
        assert_eq!(store.load("s1").unwrap(), p);
    }

    #[test]
    fn groupes_et_alignements_aller_retour() {
        // V2.3 : populations, groupes (enseignements, professeurs, salles autorisées),
        // alignements et cours de groupe / alignés sont relus à l'identique.
        let mut store = Store::open_in_memory().unwrap();
        let mut p = edt_core::defaults::demo_groups_project("g1".into());
        let a = p.alignments[0].id;
        edt_core::group_ops::add_aligned_session(&mut p, a, 0, 8 * 60, true, &[]).unwrap();
        let g = p.groups.iter().find(|g| g.name.starts_with("LV2")).unwrap().id;
        let sid = *p.group(g).unwrap().teachings.keys().next().unwrap();
        let room = p.rooms[0].id;
        p.groups.iter_mut().find(|x| x.id == g).unwrap().teachings.get_mut(&sid).unwrap().allowed_rooms = vec![room];
        assert!(!p.populations.is_empty() && !p.alignments.is_empty());
        store.save(&p, "incomplete").unwrap();
        let q = store.load("g1").unwrap();
        assert_eq!(p, q);
        assert!(q.lessons.iter().all(|l| l.align_id == Some(a) && l.group_id.is_some() && l.locked));
    }

    #[test]
    fn sauvegarde_et_reouverture() {
        let mut store = Store::open_in_memory().unwrap();
        assert_eq!(store.schema_version().unwrap(), MIGRATIONS.len() as u32);
        let p = sample();
        store.save(&p, "incomplete").unwrap();
        let q = store.load("p1").unwrap();
        assert_eq!(p, q);
        // Réenregistrement après modification.
        let mut p2 = q.clone();
        p2.name = "Autre nom".into();
        p2.lessons.pop();
        store.save(&p2, "incomplete").unwrap();
        assert_eq!(store.load("p1").unwrap(), p2);
        let list = store.list().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].lesson_count, 1);
        assert_eq!(list[0].class_count, 4);
        store.delete("p1").unwrap();
        assert!(store.list().unwrap().is_empty());
    }

    #[test]
    fn reouverture_du_fichier_et_migrations_idempotentes() {
        let dir = std::env::temp_dir().join(format!("edt-store-test-{}", now_secs() ^ std::process::id() as i64));
        let path = dir.join("projets.sqlite");
        let p = sample();
        {
            let mut store = Store::open(&path).unwrap();
            store.save(&p, "incomplete").unwrap();
        }
        {
            let store = Store::open(&path).unwrap();
            assert_eq!(store.schema_version().unwrap(), MIGRATIONS.len() as u32);
            assert_eq!(store.load("p1").unwrap(), p);
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn base_plus_recente_refusee() {
        let conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "user_version", 99).unwrap();
        let err = Store::init(conn).err().unwrap();
        assert!(err.0.contains("plus récente"));
    }
}

#[cfg(test)]
mod compat_tests {
    use super::*;

    /// Une base créée par la V1 (schéma 1, paramètres sans pause des professeurs) est migrée
    /// à l'ouverture ; le projet reste ouvrable, sans professeur, avec ses cours.
    #[test]
    fn ouverture_d_une_base_v1() {
        let dir = std::env::temp_dir().join(format!("edt-v1-{}-{}", std::process::id(), now_secs()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("v1.sqlite");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(MIGRATIONS[0]).unwrap();
            conn.pragma_update(None, "user_version", 1).unwrap();
            let settings_v1 = r#"{"grid_step":30,"days":[{"day":0,"enabled":true,"start":480,"end":1020,"closed_slots":[]}],
                "lunch":{"min_duration":90,"window_start":660,"window_end":780},
                "generation":{"time_limit_seconds":20},"preferences":{"week_balance_tolerance":60}}"#;
            conn.execute("INSERT INTO projects VALUES ('v1', 'Collège V1', '2025-2026', 1, 4, ?1, 'incomplete', 0, 0)", [settings_v1])
                .unwrap();
            conn.execute(
                "INSERT INTO subjects VALUES ('v1', 1, 0, 'Français', 'FRA', '#e57373', '[{\"minutes\":60,\"enabled\":true,\"allowed_ends\":[]}]')",
                [],
            )
            .unwrap();
            conn.execute("INSERT INTO subject_volumes VALUES ('v1', 1, '6e', 270)", []).unwrap();
            conn.execute("INSERT INTO classes VALUES ('v1', 2, 0, '6A', '6e')", []).unwrap();
            conn.execute("INSERT INTO lessons VALUES ('v1', 3, 2, 1, 0, 480, 60, 'both', 1)", []).unwrap();
        }
        let mut store = Store::open(&path).unwrap();
        assert_eq!(store.schema_version().unwrap(), MIGRATIONS.len() as u32);
        let p = store.load("v1").unwrap();
        assert!(p.teachers.is_empty());
        assert_eq!(p.lessons.len(), 1);
        assert!(p.lessons[0].locked);
        assert_eq!(p.settings.lunch.window_end, 780);
        assert!(!p.settings.teacher_lunch.enabled);
        // Réenregistrement au schéma courant.
        store.save(&p, "incomplete").unwrap();
        assert_eq!(store.load("v1").unwrap(), p);
        drop(store);
        std::fs::remove_dir_all(&dir).ok();
    }
}
