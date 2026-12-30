import { app } from '../server/app.js'
const h = (req, res) => app.fetch(req, res)
export { h as GET, h as POST, h as PUT, h as PATCH, h as DELETE, h as OPTIONS }
