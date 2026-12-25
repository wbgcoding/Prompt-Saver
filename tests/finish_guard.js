// A check that waits on something that never settles empties the event loop, and Node then
// exits 0 without a word. An async check script calls this at load and calls the returned
// function once every check has run, right before it reports.
module.exports = function finishGuard() {
  let finished = false;
  process.on("exit", (code) => {
    if (finished || code !== 0) return;
    console.log("FAIL the checks never finished");
    process.exitCode = 1;
  });
  return () => { finished = true; };
};
