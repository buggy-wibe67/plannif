// Types miroirs du modèle Rust (crates/edt-core). Toutes les heures et durées sont en minutes.

export type Level = "6e" | "5e" | "4e" | "3e";
export const LEVELS: Level[] = ["6e", "5e", "4e", "3e"];

export type Week = "even" | "odd";
export type WeekPattern = "both" | "even" | "odd";

export interface DayConfig {
  day: number;
  enabled: boolean;
  start: number;
  end: number;
  closed_slots: number[];
}

export interface LunchSettings {
  min_duration: number;
  window_start: number;
  window_end: number;
}

export interface Settings {
  grid_step: number;
  days: DayConfig[];
  lunch: LunchSettings;
  generation: { time_limit_seconds: number };
  preferences: { week_balance_tolerance: number; weights: PreferenceWeights };
  teacher_lunch: { enabled: boolean; min_duration: number };
  rooms: { enabled: boolean };
}

export type RoomKind = "ordinary" | "science" | "technology" | "computer" | "arts" | "music" | "sports" | "other";
export const ROOM_KINDS: { id: RoomKind; label: string }[] = [
  { id: "ordinary", label: "Ordinaire" },
  { id: "science", label: "Sciences" },
  { id: "technology", label: "Technologie" },
  { id: "computer", label: "Informatique" },
  { id: "arts", label: "Arts" },
  { id: "music", label: "Musique" },
  { id: "sports", label: "Installation sportive" },
  { id: "other", label: "Autre" },
];

export interface Room {
  id: number;
  name: string;
  short_name: string;
  kind: RoomKind;
  capacity: number | null;
  active: boolean;
  unavailable_even: SlotPos[];
  unavailable_odd: SlotPos[];
}

export interface RoomOption {
  room_id: number;
  ok: boolean;
  reasons: string[];
}

/** Poids des préférences (entiers ≥ 0, 0 = ignorée). */
export interface PreferenceWeights {
  class_gaps: number;
  teacher_gaps: number;
  spread_days: number;
  day_balance: number;
  subject_spread: number;
  splits: number;
  week_balance: number;
  /** Par séance hors de la salle attitrée (compatible) du professeur. */
  home_room: number;
}

export interface SlotPos {
  day: number;
  start: number;
}

export interface Teacher {
  id: number;
  name: string;
  short_name: string;
  subject_ids: number[];
  service_target: number | null;
  unavailable_even: SlotPos[];
  unavailable_odd: SlotPos[];
  /** Salle attitrée : préférence, jamais une contrainte. */
  home_room: number | null;
}

export interface DurationRule {
  minutes: number;
  enabled: boolean;
  allowed_ends: number[];
}

export interface Subject {
  id: number;
  name: string;
  short_name: string;
  color: string;
  volumes: Partial<Record<Level, number>>;
  durations: DurationRule[];
  room_kinds: RoomKind[];
}

export interface Class {
  id: number;
  name: string;
  level: Level;
  overrides: Record<string, number>;
  /** matière -> professeur */
  assignments: Record<string, number>;
  /** effectif ; null = inconnu */
  headcount: number | null;
  /** matière -> salles autorisées */
  allowed_rooms: Record<string, number[]>;
}

export interface Lesson {
  id: number;
  class_id: number;
  subject_id: number;
  day: number;
  start: number;
  duration: number;
  weeks: WeekPattern;
  locked: boolean;
  room_id: number | null;
  room_fixed: boolean;
  /** Groupe (V2.3) ; absent = classe entière. */
  group_id?: number | null;
  /** Alignement (V2.3) : séance alignée. */
  align_id?: number | null;
}

/** Population élémentaire d'une classe découpée (V2.3), sans données nominatives. */
export interface Population {
  id: number;
  class_id: number;
  name: string;
  headcount: number | null;
}

export interface GroupTeaching {
  weekly: number;
  teacher_id: number | null;
  allowed_rooms: number[];
}

/** Groupe : réunion de populations (clés : population, ou classe non découpée). */
export interface Group {
  id: number;
  name: string;
  short_name: string;
  population_ids: number[];
  /** matière -> enseignement */
  teachings: Record<string, GroupTeaching>;
}

export type Audience = { kind: "class"; id: number } | { kind: "group"; id: number };

export interface TeachingRef {
  audience: Audience;
  subject_id: number;
}

export interface Alignment {
  id: number;
  name: string;
  members: TeachingRef[];
  duration: number;
  weeks: WeekPattern;
  sessions: number;
}

export interface GroupDraft {
  id: number;
  name: string;
  short_name: string;
  population_ids: number[];
}

export interface LessonDraft {
  class_id: number;
  subject_id: number;
  day: number;
  start: number;
  duration: number;
  weeks: WeekPattern;
  locked: boolean;
  room_id: number | null;
  room_fixed: boolean;
  group_id?: number | null;
}

export interface Project {
  id: string;
  name: string;
  school_year: string;
  settings: Settings;
  subjects: Subject[];
  classes: Class[];
  lessons: Lesson[];
  teachers: Teacher[];
  rooms: Room[];
  /** V2.3 (absents si vides) */
  populations?: Population[];
  groups?: Group[];
  alignments?: Alignment[];
  next_id: number;
}

export type Severity = "error" | "incomplete" | "warning";

export interface SlotRef {
  day: number;
  start: number;
  end: number;
  week: Week | null;
}

export interface Issue {
  code: string;
  severity: Severity;
  message: string;
  class_ids: number[];
  lesson_ids: number[];
  subject_ids: number[];
  teacher_ids: number[];
  room_ids: number[];
  slots: SlotRef[];
  penalty: number;
}

export type PlanningStatus = "complete" | "incomplete" | "invalid";

export interface SubjectVolume {
  subject_id: number;
  weekly_expected: number;
  cycle_expected: number;
  even: number;
  odd: number;
  cycle_placed: number;
  average: number;
  remaining: number;
  excess: number;
}

export interface ClassReport {
  class_id: number;
  status: PlanningStatus;
  subjects: SubjectVolume[];
  total_weekly_expected: number;
  total_even: number;
  total_odd: number;
  total_remaining: number;
  groups_remaining?: number;
}

export interface GroupReport {
  group_id: number;
  subjects: SubjectVolume[];
  total_remaining: number;
}

export interface PopulationReport {
  pop: number;
  class_id: number;
  name: string;
  headcount: number | null;
  subjects: { subject_id: number; weekly_expected: number; programme: number; even: number; odd: number; cycle_placed: number }[];
  total_weekly_expected: number;
  total_even: number;
  total_odd: number;
}

export interface LunchBlock {
  class_id: number;
  pop?: number;
  week: Week;
  day: number;
  start: number;
  end: number;
}

export interface Report {
  status: PlanningStatus;
  issues: Issue[];
  classes: ClassReport[];
  groups?: GroupReport[];
  populations?: PopulationReport[];
  lunches: LunchBlock[];
  preference_penalty: number;
  error_count: number;
  incomplete_count: number;
  warning_count: number;
  teachers: TeacherReport[];
  unassigned: { class_id: number; group_id?: number | null; subject_id: number; weekly: number }[];
  teachers_ready: boolean;
}

export interface TeacherReport {
  teacher_id: number;
  assignments: { class_id: number; group_id?: number | null; subject_id: number; weekly: number }[];
  assigned_weekly: number;
  assigned_cycle: number;
  placed_even: number;
  placed_odd: number;
  placed_cycle: number;
  target: number | null;
  target_gap: number | null;
}

export interface HistoryView {
  can_undo: boolean;
  can_redo: boolean;
  undo_label: string | null;
  redo_label: string | null;
  undo_depth: number;
}

export interface StateView {
  project: Project;
  report: Report;
  dirty: boolean;
  revision: number;
  history: HistoryView;
}

export interface ProjectSummary {
  id: string;
  name: string;
  school_year: string;
  status: PlanningStatus | "complete_classes";
  class_count: number;
  lesson_count: number;
  updated_at: number;
}

export interface NewProjectInput {
  name: string;
  school_year: string;
  class_counts: [number, number, number, number];
  wednesday_afternoon_off: boolean;
}

export type GenerationMode = "classes_only" | "with_teachers";

export type Outcome = "complete" | "partial" | "infeasible" | "time_limit" | "cancelled" | "not_found" | "internal_error";
export type ClassStatus = "complete" | "infeasible" | "time_limit" | "cancelled" | "not_searched" | "unproven" | "excluded";

export interface ClassResult {
  class_id: number;
  class_name: string;
  status: ClassStatus;
  unplaced: { subject_id: number; minutes: number; group_id?: number | null }[];
  unplaced_total: number;
  nodes: number;
  elapsed_ms: number;
  explanation: string;
  component_size: number;
}

export interface GenerationResult {
  outcome: Outcome;
  mode: GenerationMode;
  teachers_complete: boolean;
  title: string;
  message: string;
  classes: ClassResult[];
  precheck: Issue[];
  proposal: { lessons: Lesson[]; next_id: number } | null;
  report: Report | null;
  elapsed_ms: number;
  nodes: number;
  first_complete_ms: number | null;
  excluded: ExcludedGroup[];
  partial_available: boolean;
  capacity: TeacherCapacity[];
  optimization: OptimizationSummary | null;
  comparison: Comparison | null;
  proposal_complete: boolean;
  rooms_missing: number;
}

export interface ExcludedGroup {
  class_ids: number[];
  class_names: string[];
  teacher_ids: number[];
  teacher_names: string[];
  reasons: string[];
  kept_lessons: number;
  kept_minutes: number;
  remaining_minutes: number;
}

export interface TeacherCapacity {
  teacher_id: number;
  teacher_name: string;
  needed_minutes: number;
  available_minutes: number;
  open_minutes: number;
  unavailable_minutes: number;
  teachings: { class_id: number; class_name: string; subject_id: number; subject_name: string; minutes: number }[];
}

export type OptStop = "budget" | "time_limit" | "cancelled" | "nothing";

export interface OptimizationSummary {
  initial_score: number;
  final_score: number;
  iterations: number;
  improvements: number;
  stop: OptStop;
  reverted: boolean;
}

export interface GapStats {
  count: number;
  minutes: number;
}

export interface AmplitudeStats {
  days: number;
  total_minutes: number;
  average_minutes: number;
  max_minutes: number;
}

export interface QualityMetrics {
  placed_minutes: number;
  remaining_minutes: number;
  class_gaps: GapStats;
  teacher_gaps: GapStats;
  class_amplitude: AmplitudeStats;
  teacher_amplitude: AmplitudeStats;
  spread_days: number;
  spread_minutes: number;
  day_imbalance_minutes: number;
  week_imbalance_minutes: number;
  same_day_repeats: number;
  extra_sessions: number;
  home_room_misses: number;
  score: number;
}

export interface PlanSide {
  errors: number;
  placed_minutes: number;
  remaining_minutes: number;
  metrics: QualityMetrics;
}

export interface Comparison {
  current: PlanSide;
  proposed: PlanSide;
}

export interface JobStatus {
  job_id: number;
  running: boolean;
  elapsed_ms: number;
  nodes: number;
  classes_done: number;
  classes_total: number;
  phase: "search" | "optimize";
  result: GenerationResult | null;
}

export interface ApiError {
  code: string;
  message: string;
  issues: Issue[];
}

export interface AppInfo {
  version: string;
  format_version: number;
  schema_version: number;
  constraints: { id: string; label: string; kind: "hard" | "soft" }[];
}

/** Salle envisagée comme salle autorisée d'un enseignement (règles du moteur). */
export interface TeachingRoomOption {
  room_id: number;
  ok: boolean;
  reasons: string[];
  notes: string[];
}

export interface AlignedPreviewMember {
  audience: Audience;
  audience_name: string;
  class_names: string[];
  subject_id: number;
  subject_name: string;
  teacher_name: string | null;
  room_options: RoomOption[];
}

/** Aperçu d'une séance alignée à une position (essai réel de la commande). */
export interface AlignedPreview {
  align_id: number;
  name: string;
  duration: number;
  weeks: WeekPattern;
  day: number;
  start: number;
  placed: number;
  sessions: number;
  members: AlignedPreviewMember[];
  refusal: string | null;
}

// ---- Parcours simplifié : répartition des services ----

export interface StaffingSettings {
  min_weekly: number;
  max_weekly: number;
}

export type TeacherRef = { kind: "existing"; id: number } | { kind: "new"; id: number };

export interface NewTeacher {
  subject_id: number;
  name: string;
  short_name: string;
  room_name: string;
}

export interface SubjectPlan {
  subject_id: number;
  subject_name: string;
  need_weekly: number;
  teachers: number;
  loads: number[];
  in_range: boolean;
  explanation: string | null;
}

export interface StaffingPlan {
  new_teachers: NewTeacher[];
  changes: { audience: Audience; subject_id: number; weekly: number; from: number | null; to: TeacherRef }[];
  subjects: SubjectPlan[];
  lessons_affected: number;
  unassigned: { audience: Audience; subject_id: number; weekly: number; level: Level }[];
}

export interface PlanOptions {
  subjects?: number[] | null;
  keep_existing?: boolean;
  allow_new_teachers?: boolean;
}

export interface TeacherTeaching {
  audience: Audience;
  audience_name: string;
  subject_id: number;
  weekly: number;
  fixed: boolean;
}

export interface TeacherStaffing {
  teacher_id: number;
  name: string;
  subjects: number[];
  room_id: number | null;
  room_name: string | null;
  teachings: TeacherTeaching[];
  summary: string;
  assigned_weekly: number;
  placed_weekly: number;
  target: number;
  max: number;
  gap: number;
  status: "under" | "ok" | "over";
  wishes: Partial<Record<Level, number>>;
  alert: string | null;
}

export interface SubjectStaffing {
  subject_id: number;
  name: string;
  need_weekly: number;
  assigned_weekly: number;
  unassigned: TeacherTeaching[];
  teacher_ids: number[];
}

export interface StaffingReport {
  min_weekly: number;
  max_weekly: number;
  classes: number;
  teachers: TeacherStaffing[];
  subjects: SubjectStaffing[];
  teachings_total: number;
  teachings_assigned: number;
  under: number;
  over: number;
}

export interface SetupPreview {
  class_names: string[];
  teachers: NewTeacher[];
  subjects: SubjectPlan[];
  rooms: number;
  min_weekly: number;
  max_weekly: number;
  assumptions: string[];
}

export interface ClassCountPreview {
  added: string[];
  removed: { class_id: number; name: string; lessons: number; locked_lessons: number }[];
  needs: [string, number, number][];
  plan: StaffingPlan;
}
