// Reading an upload (a new mapping or a new version): the mapping file, the
// JavaScript files it names, and the form fields. The file is checked with
// the validator before anything is stored; a mapping with errors is refused
// with the report, and one with scripts waits for a maintainer.

import {
  HttpError,
  LICENCE,
  MAX_FILE,
  MAX_SCRIPTS,
  text,
  turnstile,
  spend,
  validate,
} from "./_lib.js";

const SCRIPT_NAME = /^[A-Za-z0-9_][A-Za-z0-9_. -]{0,100}\.js$/;

export async function readUpload(request, env, user) {
  const type = request.headers.get("content-type") || "";
  if (!type.includes("multipart/form-data")) throw new HttpError(415, "Send the form as multipart.");
  const length = Number(request.headers.get("content-length") || 0);
  if (length > MAX_FILE * (MAX_SCRIPTS + 2)) throw new HttpError(413, "The upload is too big.");
  const form = await request.formData();
  const file = form.get("file");
  if (!file || typeof file === "string") throw new HttpError(400, "Choose a mapping file.");
  if (file.size > MAX_FILE) throw new HttpError(413, "The mapping file is over 512 KB.");
  const mappingText = await file.text();
  const report = await validate(env, request, mappingText);
  const scripts = await readScripts(form, report);
  return {
    form,
    report,
    scripts,
    action: text(form.get("action"), 10) || "publish",
    async approve() {
      // Errors block publishing; the report says why.
      if (!report.ok) throw new UploadRefused(report);
      if (scripts.missing.length) {
        throw new HttpError(400, `Add the script files the mapping names: ${scripts.missing.join(", ")}.`);
      }
      await turnstile(env, form.get("cf-turnstile-response"), request);
      await spend(env, user, "submit");
    },
  };
}

export class UploadRefused extends HttpError {
  constructor(report) {
    super(422, "The mapping has errors; fix them and upload it again.");
    this.report = report;
  }
}

async function readScripts(form, report) {
  const named = report.scripts || [];
  const given = new Map();
  for (const f of form.getAll("scripts")) {
    if (typeof f === "string") continue;
    const name = f.name.split(/[\\/]/).pop();
    if (!SCRIPT_NAME.test(name)) throw new HttpError(400, `${name}: script files end in .js and have plain names.`);
    if (f.size > MAX_FILE) throw new HttpError(413, `${name} is over 512 KB.`);
    if (!named.includes(name)) throw new HttpError(400, `${name} isn't a script the mapping names.`);
    given.set(name, await f.arrayBuffer());
  }
  if (given.size > MAX_SCRIPTS) throw new HttpError(400, `At most ${MAX_SCRIPTS} script files.`);
  return { files: given, missing: named.filter((n) => !given.has(n)) };
}

// The stored mapping: version 2 as the validator wrote it, with the
// directory's licence, the author's login when it names none, and its
// device file.
export function storedMapping(report, user) {
  const m = JSON.parse(report.mapping);
  m.licence = LICENCE;
  if (!m.author) m.author = user.login;
  // Self-contained: the device file it names rides along in `sources`, so
  // the mapping works when added from a file anywhere.
  if (report.deviceText && m.device) {
    m.sources = { ...(m.sources || {}), [`${m.device}.opendj-device`]: report.deviceText };
  }
  return JSON.stringify(m, null, 2) + "\n";
}

// Writes a version's files to the bucket; returns the mapping file's key.
export async function storeFiles(env, mappingId, number, slugName, mappingText, scripts) {
  const bucket = env.MAPPING_FILES;
  if (!bucket) throw new HttpError(503, "The mapping directory isn't set up yet.");
  const base = `mappings/${mappingId}/${number}`;
  const key = `${base}/${slugName}.opendj-mapping`;
  await bucket.put(key, mappingText, { httpMetadata: { contentType: "application/json" } });
  for (const [name, bytes] of scripts.files) {
    await bucket.put(`${base}/${name}`, bytes, { httpMetadata: { contentType: "text/javascript" } });
  }
  return key;
}
