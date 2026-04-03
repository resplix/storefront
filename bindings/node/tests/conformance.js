const { test } = require('node:test');
const assert = require('node:assert');
const fs = require('fs');
const path = require('path');
const {
  validateUserIdJs,
  normalizeCategoryJs,
  generatePathWithPartsJs,
  parsePathJs,
} = require('../index.js');

const fixturesPath = path.resolve(__dirname, '../../../spec/conformance_fixtures.json');
const fixturesJSON = fs.readFileSync(fixturesPath, 'utf8');
const fixtures = JSON.parse(fixturesJSON);

test('validateUserId conformance', (t) => {
  for (const tc of fixtures.test_cases.validate_user_id) {
    if (tc.valid) {
      assert.doesNotThrow(() => validateUserIdJs(tc.input), `Expected ${tc.input} to be valid`);
    } else {
      assert.throws(() => validateUserIdJs(tc.input), `Expected ${tc.input} to throw: ${tc.reason}`);
    }
  }
});

test('normalizeCategory conformance', (t) => {
  for (const tc of fixtures.test_cases.normalize_category) {
    if (tc.expected !== undefined) {
      assert.strictEqual(normalizeCategoryJs(tc.input), tc.expected);
    } else {
      assert.throws(() => normalizeCategoryJs(tc.input), `Expected ${tc.input} to throw: ${tc.reason}`);
    }
  }
});

test('generatePath conformance', (t) => {
  for (const tc of fixtures.test_cases.generate_path) {
    const { user_id, category, timestamp, object_id, filename } = tc.input;
    const actual = generatePathWithPartsJs(user_id, category, timestamp, object_id, filename);
    assert.strictEqual(actual, tc.expected, `Mismatch for ${tc.name}`);
  }
});

test('parsePath conformance', (t) => {
  for (const tc of fixtures.test_cases.parse_path) {
    if (tc.expected !== undefined) {
      const actual = parsePathJs(tc.input);
      assert.deepStrictEqual(actual, {
        userId: tc.expected.user_id,
        category: tc.expected.category,
        month: tc.expected.month,
        objectId: tc.expected.object_id,
        extension: tc.expected.extension
      }, `Mismatch for ${tc.name}`);
    } else {
      assert.throws(() => parsePathJs(tc.input), `Expected parsing ${tc.input} to fail`);
    }
  }
});
