export const appName = "UI SDK for GPUI";
export const docsRoute = "/";
export const gitConfig = { user: "franklinfarahani", repo: "gpui-ui-sdk", branch: "main" };
export const repository = `https://github.com/${gitConfig.user}/${gitConfig.repo}`;

/** The only place that pins the upstream UI SDK revision the port is compared with. */
export const upstream = {
  repo: "vercel-labs/ui",
  revision: "21c25165af8272747d029c06a98a1269ea0db729",
};

/** A link into the pinned upstream tree. `lines` is a range such as `69-80`. */
export function upstreamUrl(path: string, lines?: string) {
  const range = lines ? `#L${lines.replace("-", "-L")}` : "";
  return `https://github.com/${upstream.repo}/blob/${upstream.revision}/${path}${range}`;
}
