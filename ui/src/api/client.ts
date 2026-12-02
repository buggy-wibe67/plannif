// Commandes typées du service applicatif.

import { call } from "./backend";
import type {
  AppInfo,
  GenerationMode,
  Issue,
  JobStatus,
  LessonDraft,
  Level,
  NewProjectInput,
  ProjectSummary,
  Settings,
  StateView,
  Subject,
  Teacher,
  WeekPattern,
  Room,
  RoomKind,
  RoomOption,
  Alignment,
  GroupDraft,
  GroupTeaching,
  Audience,
  TeachingRoomOption,
  AlignedPreview,
  SetupPreview,
  StaffingReport,
  StaffingPlan,
  PlanOptions,
  ClassCountPreview,
} from "./types";

export type ExportViewKind = "class" | "teacher" | "room" | "group";

export const api = {
  appInfo: () => call<AppInfo>("app_info"),
  listProjects: () => call<ProjectSummary[]>("list_projects"),
  createProject: (input: NewProjectInput) => call<StateView>("create_project", { input }),
  createDemoProject: () => call<StateView>("create_demo_project"),
  createDemoRoomsProject: () => call<StateView>("create_demo_rooms_project"),
  createDemoGroupsProject: () => call<StateView>("create_demo_groups_project"),
  // Parcours simplifié
  simpleSetupPreview: (name: string, counts: number[]) => call<SetupPreview>("simple_setup_preview", { name, counts }),
  createSimpleProject: (name: string, counts: number[]) => call<StateView>("create_simple_project", { name, counts }),
  staffingReport: () => call<StaffingReport>("staffing_report"),
  planStaffing: (options: PlanOptions) => call<StaffingPlan>("plan_staffing", { options }),
  recomputeStaffing: (options: PlanOptions) => call<StateView>("recompute_staffing", { options }),
  setAssignmentFixed: (class_id: number, subject_id: number, fixed: boolean) => call<StateView>("set_assignment_fixed", { class_id, subject_id, fixed }),
  assignTeaching: (class_id: number, subject_id: number, teacher_id: number | null) => call<StateView>("assign_teaching", { class_id, subject_id, teacher_id }),
  setLevelWishes: (teacher_id: number, wishes: Partial<Record<Level, number>>) => call<StateView>("set_level_wishes", { teacher_id, wishes }),
  addSubjectTeacher: (subject_id: number) => call<StateView>("add_subject_teacher", { subject_id }),
  renameTeacherRoom: (teacher_id: number, name: string, room_name: string | null) => call<StateView>("rename_teacher_room", { teacher_id, name, room_name }),
  deleteTeacherReassign: (teacher_id: number, to: number | null) => call<StateView>("delete_teacher_reassign", { teacher_id, to }),
  classCountPreview: (counts: number[]) => call<ClassCountPreview>("class_count_preview", { counts }),
  applyClassCounts: (counts: number[], confirm: boolean) => call<StateView>("apply_class_counts", { counts, confirm }),
  setStaffingSettings: (min_weekly: number, max_weekly: number) => call<StateView>("set_staffing_settings", { min_weekly, max_weekly }),
  // Groupes et alignements (V2.3)
  splitPopulation: (key: number, names: [string, string], headcounts: [number | null, number | null]) =>
    call<StateView>("split_population", { key, names, headcounts }),
  updatePopulation: (id: number, name: string, headcount: number | null) => call<StateView>("update_population", { id, name, headcount }),
  undivideClass: (class_id: number) => call<StateView>("undivide_class", { class_id }),
  splitClassInTwo: (class_id: number, names: [string, string], short_names: [string, string], headcounts: [number | null, number | null]) =>
    call<StateView>("split_class_in_two", { class_id, names, short_names, headcounts }),
  upsertGroup: (group: GroupDraft) => call<StateView>("upsert_group", { group }),
  deleteGroup: (id: number, confirm: boolean) => call<StateView>("delete_group", { id, confirm }),
  setGroupTeaching: (group_id: number, subject_id: number, teaching: GroupTeaching | null, confirm = false) =>
    call<StateView>("set_group_teaching", { group_id, subject_id, teaching, confirm }),
  splitTeaching: (class_id: number, subject_id: number, class_weekly: number, parts: { group_id: number; weekly: number; teacher_id: number | null }[]) =>
    call<StateView>("split_teaching", { class_id, subject_id, class_weekly, parts }),
  upsertAlignment: (alignment: Alignment) => call<StateView>("upsert_alignment", { alignment }),
  deleteAlignment: (id: number) => call<StateView>("delete_alignment", { id }),
  alignmentProblems: (alignment: Alignment) => call<string[]>("alignment_problems", { alignment }),
  addAlignedSession: (align_id: number, day: number, start: number, rooms: (number | null)[] = []) =>
    call<StateView>("add_aligned_session", { align_id, day, start, rooms }),
  previewAlignedSession: (align_id: number, day: number, start: number, rooms: (number | null)[] = []) =>
    call<AlignedPreview>("preview_aligned_session", { align_id, day, start, rooms }),
  teachingRoomOptions: (audience: Audience, subject_id: number) => call<TeachingRoomOption[]>("teaching_room_options", { audience, subject_id }),
  setGroupAllowedRooms: (group_id: number, subject_id: number, rooms: number[]) =>
    call<StateView>("set_group_allowed_rooms", { group_id, subject_id, rooms }),
  upsertRoom: (room: Room) => call<StateView>("upsert_room", { room }),
  addRooms: (template: Room, prefix: string, first: number, count: number) => call<StateView>("add_rooms", { template, prefix, first, count }),
  deleteRoom: (id: number, confirm: boolean) => call<StateView>("delete_room", { id, confirm }),
  setLessonRoom: (id: number, room_id: number | null, fixed: boolean) => call<StateView>("set_lesson_room", { id, room_id, fixed }),
  setClassHeadcount: (class_id: number, headcount: number | null) => call<StateView>("set_class_headcount", { class_id, headcount }),
  setSubjectRoomKinds: (subject_id: number, kinds: RoomKind[]) => call<StateView>("set_subject_room_kinds", { subject_id, kinds }),
  setAllowedRooms: (class_id: number, subject_id: number, rooms: number[]) => call<StateView>("set_allowed_rooms", { class_id, subject_id, rooms }),
  setRoomsMode: (enabled: boolean) => call<StateView>("set_rooms_mode", { enabled }),
  assignRooms: (class_id: number | null) => call<{ state: StateView; assigned: number; unassigned: number[] }>("assign_rooms", { class_id }),
  exportTimetable: (format: "csv" | "html", view: ExportViewKind, weeks: "even" | "odd" | "both", date: string) =>
    call<{ filename: string; content: string }>("export_timetable", { format, view, weeks, date }),
  exportTimetableFile: (path: string, format: "csv" | "html", view: ExportViewKind, weeks: "even" | "odd" | "both", date: string) =>
    call<null>("export_timetable_file", { path, format, view, weeks, date }),
  roomOptions: (draft: LessonDraft, lesson_id: number | null) => call<RoomOption[]>("room_options", { draft, lesson_id }),
  openProject: (id: string) => call<StateView>("open_project", { id }),
  closeProject: () => call<null>("close_project"),
  getState: () => call<StateView | null>("get_state"),
  undo: () => call<StateView>("undo"),
  redo: () => call<StateView>("redo"),
  saveProject: () => call<StateView>("save_project"),
  duplicateProject: (id: string, name?: string) => call<ProjectSummary>("duplicate_project", { id, name }),
  deleteProject: (id: string) => call<null>("delete_project", { id }),
  exportProjectJson: () => call<{ filename: string; content: string }>("export_project_json"),
  exportProjectFile: (path: string) => call<null>("export_project_file", { path }),
  importProjectJson: (content: string) => call<ProjectSummary>("import_project_json", { content }),
  updateProjectMeta: (name: string, school_year: string) => call<StateView>("update_project_meta", { name, school_year }),

  addClass: (level: Level, name?: string) => call<StateView>("add_class", { level, name }),
  renameClass: (id: number, name: string) => call<StateView>("rename_class", { id, name }),
  deleteClass: (id: number, confirm: boolean) => call<StateView>("delete_class", { id, confirm }),
  setClassOverride: (class_id: number, subject_id: number, minutes: number | null) =>
    call<StateView>("set_class_override", { class_id, subject_id, minutes }),

  upsertSubject: (subject: Subject) => call<StateView>("upsert_subject", { subject }),
  updateSubjects: (subjects: Subject[]) => call<StateView>("update_subjects", { subjects }),
  deleteSubject: (id: number, confirm: boolean) => call<StateView>("delete_subject", { id, confirm }),

  upsertTeacher: (teacher: Teacher) => call<StateView>("upsert_teacher", { teacher }),
  deleteTeacher: (id: number, confirm: boolean) => call<StateView>("delete_teacher", { id, confirm }),

  setAssignment: (class_id: number, subject_id: number, teacher_id: number | null) =>
    call<StateView>("set_assignment", { class_id, subject_id, teacher_id }),
  assignMany: (teacher_id: number, subject_id: number, class_ids: number[]) => call<StateView>("assign_many", { teacher_id, subject_id, class_ids }),

  setSettings: (settings: Settings) => call<StateView>("set_settings", { settings }),

  addLesson: (draft: LessonDraft) => call<StateView>("add_lesson", { draft }),
  updateLesson: (id: number, draft: LessonDraft) => call<StateView>("update_lesson", { id, draft }),
  moveLesson: (id: number, day: number, start: number, weeks?: WeekPattern) => call<StateView>("move_lesson", { id, day, start, weeks }),
  deleteLesson: (id: number) => call<StateView>("delete_lesson", { id }),
  setLocked: (id: number, locked: boolean) => call<StateView>("set_locked", { id, locked }),
  setLockedAll: (class_id: number | null, locked: boolean) => call<StateView>("set_locked_all", { class_id, locked }),
  clearUnlocked: (class_id: number | null) => call<StateView>("clear_unlocked", { class_id }),

  precheck: (class_ids?: number[], mode: GenerationMode = "classes_only") => call<Issue[]>("precheck", { class_ids, mode }),
  startGeneration: (class_ids: number[] | null, time_limit_seconds: number, mode: GenerationMode, allow_partial = false) =>
    call<{ job_id: number }>("start_generation", { class_ids, time_limit_seconds, mode, allow_partial }),
  generationStatus: (job_id: number) => call<JobStatus>("generation_status", { job_id }),
  cancelGeneration: (job_id: number) => call<null>("cancel_generation", { job_id }),
  acceptProposal: (job_id: number) => call<StateView>("accept_proposal", { job_id }),
  discardProposal: (job_id: number) => call<null>("discard_proposal", { job_id }),
};
