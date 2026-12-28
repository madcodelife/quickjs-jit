//! Calls from Rust into JS keep the stack limit where it was: recursion
//! through a native function that calls back throws, whatever its depth.
use rquickjs_core::{Context, Ctx, Function, Result, Runtime};

fn call_back<'js>(ctx: Ctx<'js>, callback: Function<'js>) -> Result<()> {
    callback.call::<_, ()>(())?;
    ctx.eval::<(), _>("0")
}

/// Runs `test` in a context with `callBack`, on a thread with room for many
/// times the limit: running past it fails the assertion on the depth instead
/// of ending the process.
fn with_call_back(test: impl FnOnce(&Runtime, &Context) + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(1 << 30)
        .spawn(move || {
            let runtime = Runtime::new().unwrap();
            runtime.set_max_stack_size(1 << 20);
            let context = Context::full(&runtime).unwrap();
            context.with(|ctx| {
                let function = Function::new(ctx.clone(), call_back).unwrap();
                ctx.globals().set("callBack", function).unwrap();
                ctx.eval::<(), _>(
                    "function thrown(step) {
                        let depth = 0;
                        const f = () => {
                            if (++depth > 6000) throw new Error('past the limit');
                            step(f);
                            return 1;
                        };
                        try { f(); } catch (e) { return e.name; }
                    }",
                )
                .unwrap();
            });
            test(&runtime, &context);
        })
        .unwrap()
        .join()
        .unwrap();
}

fn eval(context: &Context, source: &str) -> String {
    context.with(|ctx| ctx.eval(source).unwrap())
}

const BESIDE: &str = "thrown(f => { callBack(() => {}); f(); })";
const THROUGH: &str = "thrown(f => callBack(f))";

#[test]
fn recursion_beside_calls_back_into_js_throws() {
    with_call_back(|_, context| assert_eq!(eval(context, BESIDE), "RangeError"));
}

#[test]
fn recursion_through_calls_back_into_js_throws() {
    with_call_back(|_, context| {
        assert_eq!(eval(context, THROUGH), "RangeError");
        // Leaving by an exception does not change what the next call has.
        assert_eq!(eval(context, THROUGH), "RangeError");
    });
}

#[test]
fn recursion_in_a_job_throws() {
    for in_context in [false, true] {
        with_call_back(move |runtime, context| {
            context.with(|ctx| {
                ctx.eval::<(), _>(format!(
                    "globalThis.result = 'not run';
                    Promise.resolve().then(() => {{ globalThis.result = {BESIDE}; }});"
                ))
                .unwrap();
                if in_context {
                    while ctx.execute_pending_job() {}
                }
            });
            while runtime.is_job_pending() {
                runtime.execute_pending_job().unwrap();
            }
            assert_eq!(eval(context, "result"), "RangeError");
        });
    }
}
