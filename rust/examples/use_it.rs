// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! A fade of 2 seconds from input 1 to input 2 with the law of the M460, without a flow or a thread.

use wbs_pods::{advance, gain, targets, Mode};

fn main() {
    let (rate, seconds) = (48_000.0, 2.0);
    let mut faders = targets(1, false); // input 1 up, input 2 off
    for _ in 0..(rate * seconds / 2.0) as usize {
        advance(Mode::Cross, &mut faders, targets(2, false), 1.0 / (rate * seconds)); // one sample
    }
    println!("half way: input 1 x {:.2}, input 2 x {:.2}", gain(Mode::Cross, faders[0]), gain(Mode::Cross, faders[1]));
}
