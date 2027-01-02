# m23-snap-from-point-tie: two axes through the point that look the same

In some views, and in turned components, two axis lines through `Reference::point` lie on the
same screen line. The cursor cannot tell them apart. The kernel already answers with the first
of them (the lower index into `Probe::axes`), as another candidate only replaces it when it is
nearer by more than 0.01 px. The property test `the_axes_are_found` did not allow for this and
failed at random.

The spec commit corrects that test and adds the fixed case
`of_two_axes_that_look_the_same_the_first_is_the_answer`. Both pass with the code as it is.

## What to do

In `app/crates/drydock-kernel/src/infer.rs`, extend the doc comment of the field
`Inference::from_point`: where two axes through the reference point look the same on screen
(within 0.01 px), it is the first of them.

No logic change. Do not change the 0.01 px rule (`clearly_nearer`) or the tests.

## Where to look

- `show Inference` (field `from_point`)
- `show clearly_nearer`
- Test: `of_two_axes_that_look_the_same_the_first_is_the_answer` in `tests/infer_from_point.rs`
