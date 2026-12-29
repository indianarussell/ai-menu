export async function up(knex) {
  await knex.schema.createTable('menu', (t) => {
    t.string('id', 120).primary()
    t.bigInteger('position').notNullable()
    t.text('data', 'longtext').notNullable()
  })
  await knex.schema.createTable('orders', (t) => {
    t.increments('id')
    t.string('token', 36).notNullable().unique()
    t.text('data', 'longtext').notNullable()
  })
}
export async function down(knex) {
  await knex.schema.dropTable('orders')
  await knex.schema.dropTable('menu')
}
