import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdtemp, writeFile, unlink, rmdir } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { buildApp } from "../server/app.js";
import { Repository } from "../server/repository.js";
const auth = {
  authorization: `Basic ${Buffer.from("reader:0123456789abcdef").toString("base64")}`,
};
const paths = [
  "health",
  "portfolio",
  "positions",
  "operations",
  "valuations",
  "wallets",
  "monitoring",
];
function fixture(fail = false) {
  return Object.fromEntries(
    paths.map((path) => [
      path,
      async (f?: unknown) => {
        if (fail)
          throw new Error(
            "postgresql://private:secret@db + SOLANA_PRIVATE_KEY",
          );
        return { endpoint: path, filters: f };
      },
    ]),
  ) as unknown as Repository;
}
test("all seven API routes require authentication", async () => {
  const app = buildApp(fixture(), {
    user: "reader",
    password: "0123456789abcdef",
  });
  try {
    for (const p of paths) {
      const r = await app.inject(`/api/${p}`);
      assert.equal(r.statusCode, 401);
      assert.match(r.headers["www-authenticate"] as string, /Basic/);
    }
  } finally {
    await app.close();
  }
});
test("authenticated GET routes and bounded pagination", async () => {
  const app = buildApp(fixture(), {
    user: "reader",
    password: "0123456789abcdef",
  });
  try {
    for (const p of paths)
      assert.equal(
        (await app.inject({ url: `/api/${p}`, headers: auth })).statusCode,
        200,
      );
    const r = await app.inject({
      url: "/api/operations?limit=10&offset=20&side=BUY&wallet=x",
      headers: auth,
    });
    assert.deepEqual(r.json().filters, {
      limit: 10,
      offset: 20,
      side: "BUY",
      wallet: "x",
    });
    for (const url of [
      "/api/operations?limit=201",
      "/api/positions?state=invalid",
      "/api/operations?side=REAL_BUY",
      "/api/valuations?from=invalid",
      "/api/operations?offset=-1",
    ])
      assert.equal((await app.inject({ url, headers: auth })).statusCode, 400);
  } finally {
    await app.close();
  }
});
test("mutations blocked; API errors hide credentials", async () => {
  const app = buildApp(fixture(true), {
    user: "reader",
    password: "0123456789abcdef",
  });
  try {
    for (const method of ["POST", "PUT", "PATCH", "DELETE"] as const)
      assert.equal(
        (await app.inject({ url: "/api/operations", method, headers: auth }))
          .statusCode,
        405,
      );
    const r = await app.inject({ url: "/api/portfolio", headers: auth });
    assert.equal(r.statusCode, 503);
    assert.doesNotMatch(r.body, /secret|private|SOLANA/);
    assert.equal(r.headers["cache-control"], "no-store");
    assert.equal(
      (await app.inject({ url: "/api/unknown", headers: auth })).statusCode,
      404,
    );
  } finally {
    await app.close();
  }
});
test("unsafe config and SQL schema rejected", () => {
  assert.throws(() => buildApp(fixture(), { user: "x", password: "short" }));
  assert.throws(
    () => new Repository("postgresql://x", "paper_v2;DROP SCHEMA public"),
  );
});
test("production static files require auth; secret paths and API fallback are absent", async () => {
  const root = await mkdtemp(join(tmpdir(), "paper-dashboard-test-"));
  await writeFile(
    join(root, "index.html"),
    "<!doctype html><title>Paper Observatory</title>",
  );
  const app = buildApp(fixture(), {
    user: "reader",
    password: "0123456789abcdef",
    staticRoot: root,
  });
  try {
    assert.equal((await app.inject("/")).statusCode, 401);
    const page = await app.inject({ url: "/", headers: auth });
    assert.equal(page.statusCode, 200);
    assert.match(page.body, /Paper Observatory/);
    for (const path of ["/.env", "/../.env", "/%2e%2e/.env", "/api/unknown"]) {
      const response = await app.inject({ url: path, headers: auth });
      assert.equal(response.statusCode, 404);
      assert.doesNotMatch(response.body, /postgresql|DASHBOARD_PASSWORD/);
    }
  } finally {
    await app.close();
    await unlink(join(root, "index.html"));
    await rmdir(root);
  }
});
