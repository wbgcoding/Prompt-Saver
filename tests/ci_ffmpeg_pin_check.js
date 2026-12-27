// CI runs the real-ffmpeg tests against the build the app itself downloads: the workflow names the
// same address and SHA-256, and requires the fixture so those tests cannot pass by skipping.
const fs = require("fs");
const path = require("path");
const assert = require("assert");

const read = (rel) => fs.readFileSync(path.join(__dirname, "..", rel), "utf8").replace(/\r\n/g, "\n");
const rust = read("src-tauri/src/ffmpeg.rs");
const ci = read(".github/workflows/ci.yml");
const helper = read("src-tauri/src/tests/rec_conversion.rs");

const url = rust.match(/const FFMPEG_URL: &str =\s*"([^"]+)"/)[1];
const sha = rust.match(/const FFMPEG_SHA256: &str = "([0-9a-f]{64})"/)[1];
assert.ok(ci.includes(`'${url}'`), "ci.yml downloads another ffmpeg than the app");
assert.ok(ci.includes(`-ne '${sha}'`), "ci.yml does not check the app's ffmpeg SHA-256");
assert.ok(/run: cargo test --lib\n[\s\S]{0,120}PS_REQUIRE_FFMPEG: "1"/.test(ci), "the CI test run does not require ffmpeg");
assert.ok(helper.includes('var_os("PS_REQUIRE_FFMPEG").is_none()'), "test_ffmpeg() ignores PS_REQUIRE_FFMPEG");
console.log("ci_ffmpeg_pin_check: ok");
