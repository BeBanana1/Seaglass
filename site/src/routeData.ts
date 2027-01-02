// Starlight prefixes the locale to every relative sidebar `link`, which turns `/try/` into a
// nonexistent `/fr/try/` on French pages (the demo lives at `/try/`). Rewrite those links to
// `/try/?lang=fr` in both the sidebar and the pagination footer so relative URLs keep working
// locally and in production.
import { defineRouteMiddleware } from "@astrojs/starlight/route-data";

export const onRequest = defineRouteMiddleware((context) => {
  const { sidebar, pagination } = context.locals.starlightRoute;
  for (const item of sidebar) {
    if (item.type === "link" && item.href === "/fr/try/") {
      item.href = "/try/?lang=fr";
    }
  }
  if (pagination.next?.href === "/fr/try/") {
    pagination.next.href = "/try/?lang=fr";
  }
});
