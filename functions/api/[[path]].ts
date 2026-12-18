import { app } from '../../src/api/app'

export const onRequest: PagesFunction = (context) => app.fetch(context.request, context.env, context as any)
