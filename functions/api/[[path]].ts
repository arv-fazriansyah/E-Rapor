export interface Env {
  API_RUST: { fetch: (req: Request) => Promise<Response> };
}

export const onRequest: PagesFunction<Env> = (context) => {
  const service = (context.env as any).API_RUST;
  if (service && typeof service.fetch === "function") {
    return service.fetch(context.request);
  }
  // Fallback (legacy TS path) if service binding is not configured.
  return import("../../src/api/app").then((m: any) => m.app.fetch(context.request, context.env, context as any));
};
