// Tests for isMatch (regular expression matching).
// Dependency-free: run with `node regex-match.test.js`.

"use strict";

var assert = require("assert");
var isMatch = require("./regex-match");

// [ s, p, expected, note ]
var cases = [
  // --- The three examples from the prompt ---
  ["aa", "a", false, "literal 'a' does not cover the whole string"],
  ["aa", "a*", true, "'a*' expands 'a' to cover 'aa'"],
  ["ab", ".*", true, "'.*' matches zero-or-more of any character"],

  // --- Classic tricky cases ---
  ["aab", "c*a*b", true, "'c*' matches zero c's, 'a*' matches 'aa'"],
  ["mississippi", "mis*is*p*.", false, "'p*.' cannot line up the tail"],
  ["mississippi", "mis*is*ip*.", true, "full pattern lines up"],

  // --- '*' interactions ---
  ["aaa", "a*a", true, "'a*' leaves one 'a' for the trailing 'a'"],
  ["aaa", "ab*a*c*a", true, "b*, c* match zero; a* absorbs the middle"],
  ["aaa", "a*aaa", true, "'a*' may match zero occurrences"],
  ["a", "ab*", true, "'b*' matches zero b's"],
  ["", "a*", true, "'a*' matches the empty string"],
  ["", "a*b*c*", true, "stacked stars all match zero"],

  // --- '.' interactions ---
  ["abc", "...", true, "three dots match three chars"],
  ["abc", "..", false, "two dots cannot cover three chars"],
  ["ab", ".*c", false, "trailing 'c' has nothing to match"],

  // --- Must cover the ENTIRE string (no partial matches) ---
  ["abcd", "d*", false, "pattern matches a prefix only, not all of s"],
  ["a", "", false, "empty pattern cannot match non-empty string"],
  ["", "", true, "empty matches empty"],
];

var failures = 0;

cases.forEach(function (c) {
  var s = c[0];
  var p = c[1];
  var expected = c[2];
  var note = c[3];
  var label =
    "isMatch(" + JSON.stringify(s) + ", " + JSON.stringify(p) + ") === " + expected;

  try {
    assert.strictEqual(isMatch(s, p), expected);
    console.log("✓ " + label + "  — " + note);
  } catch (e) {
    failures++;
    console.error("✗ " + label + "  — " + note);
    console.error("    got " + isMatch(s, p) + ", expected " + expected);
  }
});

console.log("");
if (failures) {
  console.error(failures + " of " + cases.length + " test(s) FAILED.");
  process.exit(1);
} else {
  console.log("All " + cases.length + " tests passed.");
}
