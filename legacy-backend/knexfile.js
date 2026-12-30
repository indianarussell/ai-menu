const client = process.env.DB_CLIENT || 'better-sqlite3'
const lite = client === 'better-sqlite3'
export default {
  client,
  connection: lite ? { filename: './dev.sqlite' } : process.env.DATABASE_URL,
  useNullAsDefault: lite,
  ...(lite ? {} : { pool: { min: 0, max: 5 } }),
  migrations: { directory: './migrations' },
  seeds: { directory: './seeds' },
}
