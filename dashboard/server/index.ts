import { fileURLToPath } from "node:url";
import { buildApp } from "./app.js";
import { Repository } from "./repository.js";

const required = (name: string) => {
  const value = process.env[name];
  if (!value) throw new Error(`Missing ${name}`);
  return value;
};
try {
  const repo = new Repository(
    required("DASHBOARD_DATABASE_URL"),
    process.env.DASHBOARD_DB_SCHEMA ?? "paper_v2",
  );
  const app = buildApp(repo, {
    user: required("DASHBOARD_USER"),
    password: required("DASHBOARD_PASSWORD"),
    staticRoot: fileURLToPath(new URL("../client", import.meta.url)),
  });
  app.addHook("onClose", () => repo.pool.end());
  for (const signal of ["SIGINT", "SIGTERM"])
    process.on(signal, () => {
      void app.close();
    });
  await app.listen({
    port: Number(process.env.PORT ?? 8080),
    host: process.env.HOST ?? "0.0.0.0",
  });
  console.info(
    "Paper dashboard listening; authentication enabled; read-only API",
  );
} catch {
  console.error(
    "Dashboard startup failed. Check required dashboard configuration; secrets are never logged.",
  );
  process.exitCode = 1;
}
