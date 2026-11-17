import Fastify from "fastify";
import staticFiles from "@fastify/static";
import { createHash, timingSafeEqual } from "node:crypto";
import { resolve } from "node:path";
import type { Repository, Filters } from "./repository.js";

export interface Config {
  user: string;
  password: string;
  staticRoot?: string;
}
const equal = (a: string, b: string) =>
  timingSafeEqual(
    createHash("sha256").update(a).digest(),
    createHash("sha256").update(b).digest(),
  );
export function buildApp(repo: Repository, config: Config) {
  if (!config.user || config.password.length < 16 || config.user.includes(":"))
    throw new Error(
      "Dashboard credentials required (password >=16 characters)",
    );
  const app = Fastify({
    logger: false,
    trustProxy: false,
    requestTimeout: 15000,
    bodyLimit: 1024,
  });
  app.addHook("onRequest", async (req, reply) => {
    reply
      .header("Cache-Control", "no-store")
      .header("X-Content-Type-Options", "nosniff")
      .header("X-Frame-Options", "DENY")
      .header("Referrer-Policy", "no-referrer")
      .header(
        "Content-Security-Policy",
        "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'",
      );
    const authorization = req.headers.authorization ?? "";
    const supplied = authorization.startsWith("Basic ")
      ? Buffer.from(authorization.slice(6), "base64").toString("utf8")
      : "";
    if (!equal(supplied, `${config.user}:${config.password}`))
      return reply
        .code(401)
        .header(
          "WWW-Authenticate",
          'Basic realm="Paper Observatory", charset="UTF-8"',
        )
        .send({ error: "Authentification requise" });
    if (req.method !== "GET" && req.method !== "HEAD")
      return reply
        .code(405)
        .header("Allow", "GET, HEAD")
        .send({ error: "Lecture seule" });
  });
  app.setErrorHandler((error, _req, reply) => {
    if (error && typeof error === "object" && "validation" in error)
      return reply.code(400).send({ error: "Filtres invalides" });
    return reply
      .code(503)
      .send({
        error:
          "Lecture PostgreSQL indisponible. Vérifier la configuration et les permissions du dashboard.",
      });
  });
  const string = { type: "string", maxLength: 128 };
  const date = { type: "string", format: "date-time" };
  const query = (extra: object, max = 200) => ({
    querystring: {
      type: "object",
      additionalProperties: false,
      properties: {
        limit: {
          type: "integer",
          minimum: 1,
          maximum: max,
          default: Math.min(max, 50),
        },
        offset: { type: "integer", minimum: 0, maximum: 1000000, default: 0 },
        ...extra,
      },
    },
  });
  app.get("/api/health", () => repo.health());
  app.get("/api/portfolio", () => repo.portfolio());
  app.get<{ Querystring: Filters }>(
    "/api/positions",
    {
      schema: query({
        wallet: string,
        mint: string,
        state: { type: "string", enum: ["open", "closed"] },
      }),
    },
    (req) => repo.positions(req.query),
  );
  app.get<{ Querystring: Filters }>(
    "/api/operations",
    {
      schema: query({
        wallet: string,
        mint: string,
        status: string,
        side: { type: "string", enum: ["BUY", "SELL"] },
        from: date,
        to: date,
      }),
    },
    (req) => repo.operations(req.query),
  );
  app.get<{ Querystring: Filters }>(
    "/api/valuations",
    { schema: query({ from: date, to: date }, 2000) },
    (req) => repo.valuations(req.query),
  );
  app.get("/api/wallets", () => repo.wallets());
  app.get("/api/monitoring", () => repo.monitoring());
  if (config.staticRoot) {
    app.register(staticFiles, {
      root: resolve(config.staticRoot),
      index: "index.html",
    });
  }
  app.setNotFoundHandler((_req, reply) =>
    reply.code(404).send({ error: "Ressource inconnue" }),
  );
  return app;
}
