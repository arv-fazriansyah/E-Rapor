import { sqliteTable, text, integer, uniqueIndex } from 'drizzle-orm/sqlite-core'

export const schools = sqliteTable('schools', {
  id: text('id').primaryKey(),
  name: text('name'),
  npsn: text('npsn'),
  email: text('email'),
  address: text('address'),
  village: text('village'),
  district: text('district'),
  regency: text('regency'),
  principalName: text('principal_name'),
  principalNip: text('principal_nip'),
  licenseCode: text('license_code'),
  status: text('status').notNull().default('active'),
  createdAt: text('created_at').notNull(),
})

export const users = sqliteTable('users', {
  id: text('id').primaryKey(),
  schoolId: text('school_id').notNull().references(() => schools.id),
  role: text('role', { enum: ['admin', 'teacher'] }).notNull(),
  name: text('name').notNull(),
  email: text('email').notNull().unique(),
  passwordHash: text('password_hash').notNull(),
  nip: text('nip'),
  createdAt: text('created_at').notNull(),
})

export const sessions = sqliteTable('sessions', {
  id: text('id').primaryKey(),
  userId: text('user_id').references(() => users.id),
  classId: text('class_id').references(() => classes.id),
  expiresAt: text('expires_at').notNull(),
})

export const schoolYears = sqliteTable('school_years', {
  id: text('id').primaryKey(),
  schoolId: text('school_id').notNull().references(() => schools.id),
  label: text('label').notNull(), // e.g. 2026/2027
  active: integer('active', { mode: 'boolean' }).notNull().default(true),
})

export const semesters = sqliteTable('semesters', {
  id: text('id').primaryKey(),
  schoolYearId: text('school_year_id').notNull().references(() => schoolYears.id),
  name: text('name', { enum: ['Ganjil', 'Genap'] }).notNull(),
  reportDate: text('report_date'), // ISO date
})

export const classes = sqliteTable('classes', {
  id: text('id').primaryKey(),
  schoolId: text('school_id').notNull().references(() => schools.id),
  schoolYearId: text('school_year_id').notNull().references(() => schoolYears.id),
  rombel: text('rombel').notNull(),
  gradeLevel: text('grade_level').notNull(), // I..VI
  phase: text('phase').notNull(), // A/B/C
  token: text('token').notNull(),
})

export const classTeachers = sqliteTable('class_teachers', {
  id: text('id').primaryKey(),
  classId: text('class_id').notNull().references(() => classes.id),
  userId: text('user_id').notNull().references(() => users.id),
  isHomeroom: integer('is_homeroom', { mode: 'boolean' }).notNull().default(true),
})

export const students = sqliteTable('students', {
  id: text('id').primaryKey(),
  schoolId: text('school_id').notNull().references(() => schools.id),
  schoolYearId: text('school_year_id').references(() => schoolYears.id),
  nis: text('nis'),
  nisn: text('nisn'),
  name: text('name').notNull(),
  nickname: text('nickname'),
  gender: text('gender'), // L/P
  birthPlace: text('birth_place'),
  birthDate: text('birth_date'),
  religion: text('religion'),
  address: text('address'),
  rt: text('rt'),
  rw: text('rw'),
  hamlet: text('hamlet'),
  village: text('village'),
  district: text('district'),
  fatherName: text('father_name'),
  motherName: text('mother_name'),
  fatherJob: text('father_job'),
  motherJob: text('mother_job'),
  rombelSource: text('rombel_source'),
})

export const classStudents = sqliteTable('class_students', {
  id: text('id').primaryKey(),
  classId: text('class_id').notNull().references(() => classes.id),
  studentId: text('student_id').notNull().references(() => students.id),
  absentS: integer('absent_s').notNull().default(0),
  absentI: integer('absent_i').notNull().default(0),
  absentA: integer('absent_a').notNull().default(0),
  previousEducation: text('previous_education'),
  status: text('status').notNull().default('aktif'), // aktif | mutasi | keluar | lulus
  leftAt: text('left_at'),
})

export const subjects = sqliteTable('subjects', {
  id: text('id').primaryKey(),
  schoolId: text('school_id').notNull().references(() => schools.id),
  name: text('name').notNull(),
  groupName: text('group_name'),
  sortOrder: integer('sort_order').notNull().default(0),
})

export const classSubjects = sqliteTable('class_subjects', {
  id: text('id').primaryKey(),
  classId: text('class_id').notNull().references(() => classes.id),
  subjectId: text('subject_id').notNull().references(() => subjects.id),
  kkm: integer('kkm').notNull().default(60),
  active: integer('active', { mode: 'boolean' }).notNull().default(true),
  sortOrder: integer('sort_order').notNull().default(0),
})

export const tps = sqliteTable('tps', {
  id: text('id').primaryKey(),
  schoolId: text('school_id').references(() => schools.id), // null = global seed
  subjectName: text('subject_name').notNull(),
  phase: text('phase').notNull(),
  grade: text('grade'),
  cpSource: text('cp_source'),
  version: text('version'),
  text: text('text').notNull(),
  sortOrder: integer('sort_order').notNull().default(0),
})

export const classTps = sqliteTable('class_tps', {
  id: text('id').primaryKey(),
  classId: text('class_id').notNull().references(() => classes.id),
  tpId: text('tp_id').references(() => tps.id),
  subjectId: text('subject_id').notNull().references(() => subjects.id),
  active: integer('active', { mode: 'boolean' }).notNull().default(true),
  customText: text('custom_text'),
  sortOrder: integer('sort_order').notNull().default(0),
})

export const grades = sqliteTable('grades', {
  id: text('id').primaryKey(),
  classStudentId: text('class_student_id').notNull().references(() => classStudents.id),
  classSubjectId: text('class_subject_id').notNull().references(() => classSubjects.id),
  semesterId: text('semester_id').notNull().references(() => semesters.id),
  score: integer('score'),
}, (t) => [uniqueIndex('grades_unique').on(t.classStudentId, t.classSubjectId, t.semesterId)])

export const reportNotes = sqliteTable('report_notes', {
  id: text('id').primaryKey(),
  classStudentId: text('class_student_id').notNull().references(() => classStudents.id),
  semesterId: text('semester_id').notNull().references(() => semesters.id),
  teacherNote: text('teacher_note'),
  promotionStatus: text('promotion_status'), // naik kelas / tinggal / lulus (Genap only)
}, (t) => [uniqueIndex('report_notes_unique').on(t.classStudentId, t.semesterId)])
