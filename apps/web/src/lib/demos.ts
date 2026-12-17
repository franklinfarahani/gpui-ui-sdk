// Names, files and commands of the component demos. Pure, so tests and the build share them.

const idPattern = /^[a-z][a-z0-9]*(?:-[a-z0-9]+)*\/[a-z][a-z0-9]*(?:-[a-z0-9]+)*$/;

/** The file of a demo id such as `select/search-groups`. Throws for any other shape. */
export function demoFile(id: string) {
  if (!idPattern.test(id))
    throw new Error(`Demo name "${id}" must look like component/demo-name, in kebab case`);
  return `examples/demos/${id.replaceAll("-", "_")}.rs`;
}

/** The desktop command that runs a demo. */
export function demoCommand(id: string) {
  return `cargo run --locked --example demos -- ${id}`;
}

/** True when the demo source calls `log(...)`, so its page needs a console panel. */
export function logsOutput(source: string) {
  return /(^|[^\w.])log\(/m.test(source.replace(/\/\/.*$/gm, ""));
}

/** `select/search-groups` as `Search groups`. */
export function demoTitle(name: string) {
  const words = name.split("/").pop()!.replaceAll("-", " ");
  return words[0].toUpperCase() + words.slice(1);
}
