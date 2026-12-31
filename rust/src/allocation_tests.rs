// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The proof that a warm pass of a POD16 allocates nothing, frees nothing and opens no file, and what comes one look of the
//! opener thread later (WardBeckSystems/WBSps.ca-Site-building-tools#64). The looks run between the passes, not counted.

use super::recording_tests::{alone, source_name, Studio};
use wbs_pass_proof::{watch, Counting, Found};
use wbs_rackio::block_loop::BlockWorker;
use wbs_rackio::lock;

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// Checks `passes` passes, each by itself.
fn check(studio: &mut Studio, passes: usize, when: &str) {
    for pass in 0..passes {
        studio.feed(|_| true);
        let found = watch(|| {
            studio.worker.pass();
        });
        assert_eq!(found, Found::NOTHING, "{when}, pass {pass}");
        studio.look();
    }
}

#[test]
fn a_warm_pass_allocates_nothing_and_opens_no_file() {
    let _alone = alone();
    let mut studio = Studio::new();
    studio.settle();
    check(&mut studio, 100, "with no input");
    studio.patch(&source_name(0), &source_name(1), &source_name(3));
    studio.settle();
    check(&mut studio, 700, "with two inputs and the DUCKER");
    lock(&studio.pod).select = 2;
    check(&mut studio, 700, "in a fade");
    studio.patch(&source_name(2), "test-missing", "");
    check(&mut studio, 700, "with a wider input and one that is not there");
}

/// An input that its writer makes again, wider, comes back after the next look of the opener thread. Until then it stays the
/// clock, and the output goes on at its old width.
#[test]
fn an_input_that_comes_again_leaves_no_gap_in_the_output() {
    let _alone = alone();
    let mut studio = Studio::new();
    studio.patch(&source_name(0), &source_name(1), "");
    studio.settle();
    studio.run(100, |_| true);
    let output = |studio: &Studio| lock(&studio.pod).output.clone().expect("the output is there");
    let before = output(&studio);
    let sequence = before.write_sequence();
    studio.make_again(0, 4);
    studio.feed(|_| true);
    studio.worker.pass();
    assert!(studio.worker.inputs[0].reader.is_none() && studio.worker.lead.at() == Some(0), "the flow opens now, and is still the clock");
    assert!(std::sync::Arc::ptr_eq(&before, &output(&studio)), "the old output stays until the opener thread looks");
    studio.look();
    studio.run(4, |_| true);
    assert!(before.write_sequence() > sequence, "the old output went on");
    assert_eq!((output(&studio).channel_count, studio.worker.lead.at()), (4, Some(0)));
}

/// The error of a flow that is not there goes away with the flow.
#[test]
fn a_problem_ends_with_its_flow() {
    let _alone = alone();
    let mut studio = Studio::new();
    studio.patch("test-missing", "", "");
    studio.settle();
    assert_eq!(lock(&studio.pod).error, "INPUT 1: test-missing not found");
    studio.patch("", "", "");
    studio.settle();
    assert_eq!(lock(&studio.pod).error, "");
}
