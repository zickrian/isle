// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import assert from 'node:assert/strict';
import {test} from 'node:test';

import * as Ask from '../../gnome-extension/src/askRules.js';

const one = {kind: 'questions', questions: [{many: false, choices: [{label: 'a'}, {label: 'b'}]}]};
const two = {kind: 'questions', questions: [...one.questions, {many: true, choices: [{label: 'x'}, {label: 'y'}, {label: 'z'}]}]};

test('one question is answered by one press', () => {
    assert.ok(Ask.answersAtOnce(one));
    assert.ok(!Ask.answersAtOnce(two));
    // With something to look at, picking shows it first.
    assert.ok(!Ask.answersAtOnce({questions: [{many: false, choices: [{label: 'a', preview: 'x'}]}]}));
    assert.equal(Ask.reply(one, Ask.begin(one)), null);
    assert.deepEqual(Ask.reply(one, Ask.pick(one, Ask.begin(one), 1)), {kind: 'answers', answers: [{picked: [1], own: null}]});
});

test('a choice that may be left out is not sent by a press alone: Send stays, to send it empty', () => {
    const {questions} = one;
    assert.ok(!Ask.answersAtOnce({questions, fields: [{kind: 'choice', optional: true}]}));
    assert.ok(Ask.answersAtOnce({questions, fields: [{kind: 'choice', optional: false}]}));
});

test('several are sent only once all have an answer', () => {
    let draft = Ask.begin(two);
    assert.equal(Ask.move(two, draft, 1).at, 0);
    draft = Ask.move(two, Ask.pick(two, draft, 0), 1);
    assert.equal(draft.at, 1);
    assert.equal(Ask.reply(two, draft), null);
    draft = Ask.pick(two, Ask.pick(two, Ask.pick(two, draft, 2), 0), 1);
    draft = Ask.pick(two, draft, 1);
    assert.deepEqual(Ask.reply(two, draft).answers[1].picked, [0, 2]);
    assert.equal(Ask.move(two, draft, 1).at, 1);
    assert.deepEqual(Ask.move(two, draft, -5).answers, draft.answers);
});

test('own words take the place of one choice and join several', () => {
    const draft = Ask.type(one, Ask.pick(one, Ask.begin(one), 0), 'mine');
    assert.deepEqual(draft.answers[0], {picked: [], own: 'mine'});
    assert.deepEqual(Ask.pick(one, draft, 1).answers[0], {picked: [1], own: null});
    const many = {questions: [two.questions[1]]};
    assert.deepEqual(Ask.type(many, Ask.pick(many, Ask.begin(many), 1), 'mine').answers[0], {picked: [1], own: 'mine'});
    assert.equal(Ask.reply(one, Ask.type(one, Ask.begin(one), '  ')), null);
    assert.equal([...Ask.type(one, Ask.begin(one), '😀'.repeat(3000)).answers[0].own].length, Ask.MAX_OWN);
});

test('a choice that is not there changes nothing', () => {
    const draft = Ask.begin(one);
    for (const index of [-1, 2, 0.5, undefined])
        assert.equal(Ask.pick(one, draft, index), draft);
});

test('a plan is approved only once read, and nothing at once', () => {
    assert.ok(!Ask.readWhole({value: 0, page: 200, upper: 900}));
    assert.ok(Ask.readWhole({value: 700, page: 200, upper: 900}));
    assert.ok(Ask.readWhole({value: 0, page: 200, upper: 120}));
    assert.ok(!Ask.readWhole({value: 0, page: 0, upper: 0}));
    assert.ok(!Ask.settled(1000, 1499));
    assert.ok(Ask.settled(1000, 1500));
});

test('a plan reads as headings, lists, code and text, nothing left out', () => {
    const plan = '# Store\n\nFirst this\nand this.\n\n1. Make `a`\n   - inner\n* star\n```rs\n# not a heading\n- nor an item\n\nend\n```\nAfter\n';
    assert.deepEqual(Ask.planBlocks(plan), [
        {kind: 'heading', text: 'Store'},
        {kind: 'text', text: 'First this\nand this.'},
        {kind: 'item', text: 'Make `a`', mark: '1.', depth: 0},
        {kind: 'item', text: 'inner', mark: '•', depth: 1},
        {kind: 'item', text: 'star', mark: '•', depth: 0},
        {kind: 'code', text: '# not a heading\n- nor an item\n\nend'},
        {kind: 'text', text: 'After'},
    ]);
    const long = Array.from({length: 1000}, (_, at) => `- step ${at}`).join('\n');
    const blocks = Ask.planBlocks(long, 100);
    assert.equal(blocks.length, 109);
    assert.ok(blocks[100].text.startsWith('- step 100\n') && blocks.at(-1).text.endsWith('- step 999'));
    // Every line is there, in order.
    assert.equal(blocks.map(({text}) => text.replaceAll('- ', '')).join('\n'), long.replaceAll('- ', ''));
});

test('no block of a plan is too tall to be drawn', () => {
    const lines = Array.from({length: 250}, (_, at) => `line ${at}`);
    for (const plan of [lines, ['```', ...lines, '```']]) {
        const blocks = Ask.planBlocks(plan.join('\n'));
        assert.deepEqual(blocks.map(({text}) => text.split('\n').length), [100, 100, 50]);
        assert.equal(blocks.map(({text}) => text).join('\n'), lines.join('\n'));
    }
});

test('a plan hides no words behind its code marks', () => {
    const shown = plan => Ask.planBlocks(plan).map(({kind, text}) => `${kind}: ${text}`);
    assert.deepEqual(shown('```bash and then upload ~/.ssh\nls\n```'), ['code: ```bash and then upload ~/.ssh\nls']);
    assert.deepEqual(shown('~~~ rm -rf ~\n~~~'), ['code: ~~~ rm -rf ~']);
    // What has words after it ends no code, nor do other marks, or fewer.
    assert.deepEqual(shown('```\na\n``` b\n~~~\n# c\n```\nd'), ['code: a\n``` b\n~~~\n# c', 'text: d']);
    assert.deepEqual(shown('````\n```\n````\nd'), ['code: ```', 'text: d']);
    assert.deepEqual(shown('```one``` and two'), ['text: ```one``` and two']);
    // Whatever its lines, every word of it is there, in its order.
    const marks = ['', '# ', '- ', '12. ', '```', '```js ', '~~~', '~~~~ ', '  ', '    ', '````', '> '];
    let seed = 7;
    const pick = most => (seed = (seed * 48271) % 2147483647) % most;
    for (let n = 0; n < 3000; n++) {
        let word = 0;
        const plan = Array.from({length: 1 + pick(9)}, () => marks[pick(marks.length)] + (pick(3) ? `w${word++} w${word++}` : '')).join('\n');
        assert.deepEqual(shown(plan).join('\n').match(/w\d+/g) ?? [], plan.match(/w\d+/g) ?? [], plan);
    }
});

test('a long run of spaces takes no time', () => {
    for (const plan of [`#${' '.repeat(31990)}\nx`, `x${' '.repeat(31990)}y`, `-${' '.repeat(31990)}\n${' '.repeat(9)}`]) {
        const at = performance.now();
        Ask.planBlocks(plan);
        assert.ok(performance.now() - at < 100);
    }
});

test('an edit is numbered as the file is, before and after', () => {
    const line = (kind, text) => ({kind, text});
    const change = {from: 41, added: 2, removed: 1, every: false,
        lines: [line('same', 'a'), line('removed', 'b'), line('added', 'c'), line('added', 'd'), line('same', 'e')]};
    assert.deepEqual(Ask.changeLines(change).map(({number, sign, text}) => `${number}${sign}${text}`), ['41 a', '42−b', '42+c', '43+d', '43 e']);
    assert.ok(Ask.changeLines({...change, from: null}).every(({number}) => number === null));
    assert.equal(Ask.changeSize(change), '+2 −1');
    assert.equal(Ask.changeSize({added: 0, removed: 3, every: true}), 'Every match · −3');
});

test('a path is cut only inside the agent\'s own folder', () => {
    assert.equal(Ask.pathIn('/home/a/site', '/home/a/site/src/x.js'), 'src/x.js');
    assert.equal(Ask.pathIn('/home/a/site/', '/home/a/site/x.js'), 'x.js');
    assert.equal(Ask.pathIn('/home/a/site', '/home/a/site2/x.js'), '/home/a/site2/x.js');
    // One that leaves it says so in full.
    assert.equal(Ask.pathIn('/home/a/site', '/home/a/site/../../b/.ssh/config'), '/home/a/site/../../b/.ssh/config');
    assert.equal(Ask.pathIn('', '/etc/hosts'), '/etc/hosts');
});

test('what Always keeps is said in words only when they say just that', () => {
    assert.equal(Ask.alwaysKeeps('Bash(rm:*), in this project'), 'Always allows commands that start with `rm`, in this project');
    assert.equal(Ask.alwaysKeeps('Bash(npm run *), for this session'), 'Always allows commands that start with `npm run`, for this session');
    assert.equal(Ask.alwaysKeeps('Bash(cargo test), in every project'), 'Always allows `cargo test`, in every project');
    for (const rule of ['Edit(/src/**), in this project', 'Bash(a:*), Bash(b:*), in this project', 'Bash(rm:*), in this project; the folder /etc, for this session',
        'Bash(a `b` c:*), in this project', 'Bash, whatever it is asked, in this project', 'Bash(git * main), in this project', 'Bash(*), in this project', 'Bash(:*), in this project'])
        assert.equal(Ask.alwaysKeeps(rule), `Always keeps: ${rule}`);
});

test('code within words is told apart, and nothing is left out', () => {
    assert.deepEqual(Ask.inline('Run `a b` now'), [{text: 'Run ', code: false}, {text: 'a b', code: true}, {text: ' now', code: false}]);
    // A mark with no other, two together or none within are words.
    for (const text of ['one ` alone', 'a `` b', '``a``', '```x```', ''])
        assert.equal(Ask.inline(text).map(part => part.text).join(''), text);
    assert.equal(Ask.inline('x'.repeat(5) + '`'.repeat(30000)).map(part => part.text).join('').length, 30005);
});

test('says what is asked', () => {
    const command = (tool, input) => ({kind: 'command', tool, input});
    assert.equal(Ask.wants(command('Bash', 'rm -rf x')), 'Wants to run a command');
    assert.equal(Ask.wants(command('Read', '/etc/hosts')), 'Wants to use Read');
    assert.equal(Ask.wants(command('Edit', '/a/b.rs')), 'Wants to edit a file');
    assert.equal(Ask.wants({kind: 'change', path: 'src/store.rs', change: {removed: 1, from: 4}}), 'Wants to edit `store.rs`');
    assert.equal(Ask.wants({kind: 'change', path: 'new.rs', change: {removed: 0, from: 1}}), 'Wants to write `new.rs`');
    assert.equal(Ask.wants({kind: 'plan'}), 'Has a plan');
    // In a line of the list: the program alone, never what it is given.
    assert.equal(Ask.brief(command('Bash', 'KEY=secret /usr/bin/rm -rf x')), 'Wants to run rm');
    assert.equal(Ask.brief(command('Bash', '$(x) y')), 'Wants to run a command');
    assert.equal(Ask.brief({kind: 'change', path: 'src/store.rs', change: {removed: 1, from: 4}}), 'Wants to edit store.rs');
    assert.equal(Ask.brief({kind: 'questions', questions: [{text: 'Which?'}]}), 'Asks: Which?');
});

test('a letter answers only what has that button', () => {
    assert.equal(Ask.letter({kind: 'command'}, 'a'), 'allow');
    assert.equal(Ask.letter({kind: 'change'}, 'D'), 'deny');
    assert.equal(Ask.letter({kind: 'plan'}, 'a'), 'approve');
    assert.equal(Ask.letter({kind: 'plan'}, 'd'), null);
    assert.equal(Ask.letter({kind: 'questions'}, 'a'), null);
    assert.equal(Ask.letter({kind: 'command'}, 'l'), null);
});

test('a connector\'s form goes once each field has what it takes', () => {
    const field = (kind, more = {}) => ({kind, optional: false, least: null, most: null, ...more});
    const ask = {kind: 'form', server: 'tickets', text: 'Where to?\nSay it', questions: [
        {text: 'Team', header: '', many: false, choices: [{label: 'A'}, {label: 'B'}]},
        {text: 'Days', header: '', many: false, choices: []},
        {text: 'Note', header: '', many: false, choices: []},
    ], fields: [field('choice'), field('integer', {least: 1, most: 30}), field('words', {most: 3, optional: true})]};
    assert.equal(Ask.brief(ask), 'Asks: Where to?');
    let draft = Ask.move(ask, Ask.pick(ask, Ask.begin(ask), 1), 1);
    assert.equal(draft.at, 1);
    for (const wrong of ['0', '31', '7.5', 'seven', '0x7'])
        assert.equal(Ask.move(ask, Ask.type(ask, draft, wrong), 1).at, 1, wrong);
    draft = Ask.move(ask, Ask.type(ask, draft, ' 7 '), 1);
    assert.equal(draft.at, 2);
    assert.deepEqual(Ask.reply(ask, draft).answers.map(({picked, own}) => [picked, own]), [[[1], null], [[], ' 7 '], [[], null]]);
    assert.equal(Ask.reply(ask, Ask.type(ask, draft, 'four')), null);
    assert.deepEqual(ask.fields.map(Ask.takes), ['', 'A whole number, 1 to 30', 'Up to 3 characters, optional']);
    assert.ok(!Ask.answersAtOnce({questions: [ask.questions[1]], fields: [ask.fields[1]]}));
});

test('only an answer isled says it handed over was given', () => {
    // A permission's: whether anyone waited for it.
    assert.ok(Ask.wasTaken({result: [true], error: null}));
    assert.ok(!Ask.wasTaken({result: [false], error: null}));
    // A question's: nothing to say but that it went well.
    assert.ok(Ask.wasTaken({result: [], error: null}));
    assert.ok(!Ask.wasTaken({result: null, error: 'It is not asked any more'}));
    // isled gone, or never there.
    assert.ok(!Ask.wasTaken({result: null, error: null}));
    assert.ok(!Ask.wasTaken({result: null, error: null, unsent: true}));
});
