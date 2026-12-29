import { handle } from 'hono/vercel'
import { app } from '../server/app.js'
const h = handle(app)
export { h as GET, h as POST, h as PUT, h as PATCH, h as DELETE, h as OPTIONS }
