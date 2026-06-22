// Regular expression matching with support for '.' and '*'.
//
//   '.'  matches any single character.
//   '*'  matches zero or more of the preceding element.
//
// The match must cover the ENTIRE input string, not just a prefix.

"use strict";

/**
 * Determine whether the pattern `p` matches the whole string `s`.
 *
 * Approach: bottom-up dynamic programming.
 *   dp[i][j] is true when the suffix s.slice(i) matches the suffix p.slice(j).
 *   We fill the table from the end of both strings back to the start, so
 *   dp[0][0] ends up answering the whole problem.
 *
 * The only interesting case is a "*", which always pairs with the element
 * before it (e.g. "a*", ".*"). For such a token there are two ways to match:
 *   1. Treat it as zero occurrences and skip past "x*"  -> dp[i][j + 2]
 *   2. Consume one matching char of s and stay on "x*"  -> dp[i + 1][j]
 *
 * Time:  O(m * n)
 * Space: O(m * n)   (m = s.length, n = p.length)
 *
 * @param {string} s input string (lowercase English letters)
 * @param {string} p pattern (lowercase letters, '.', and '*')
 * @returns {boolean} true if `p` matches the entire string `s`
 */
function isMatch(s, p) {
  var m = s.length;
  var n = p.length;

  // dp[i][j] === true  =>  s.slice(i) matches p.slice(j)
  var dp = [];
  for (var row = 0; row <= m; row++) {
    dp.push(new Array(n + 1).fill(false));
  }

  // An empty pattern matches an empty string.
  dp[m][n] = true;

  for (var i = m; i >= 0; i--) {
    for (var j = n - 1; j >= 0; j--) {
      // Does the current char of s match the current pattern token?
      var firstMatch = i < m && (p[j] === s[i] || p[j] === ".");

      if (j + 1 < n && p[j + 1] === "*") {
        // "x*": either skip it entirely, or consume one char and repeat.
        dp[i][j] = dp[i][j + 2] || (firstMatch && dp[i + 1][j]);
      } else {
        // Plain single-character (or '.') match: advance both strings.
        dp[i][j] = firstMatch && dp[i + 1][j + 1];
      }
    }
  }

  return dp[0][0];
}

// Export for Node (tests); harmless in the browser where `module` is undefined.
if (typeof module !== "undefined" && module.exports) {
  module.exports = isMatch;
}
