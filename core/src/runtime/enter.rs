//! The engine functions which run JS, for calls from Rust.
//!
//! With `parallel` the runtime may have moved to another thread since the last call, so the stack
//! top has to be updated first. That is done for the outermost call only: a nested call (JS calling
//! Rust calling JS) runs further down the same stack, and moving the stack top there would let the
//! stack grow past the limit set with `set_max_stack_size`.

#[cfg(not(feature = "parallel"))]
pub(crate) use crate::qjs::{
    JS_Call, JS_CallConstructor, JS_CallConstructor2, JS_Eval, JS_EvalFunction,
    JS_ExecutePendingJob,
};
#[cfg(feature = "parallel")]
pub(crate) use parallel::*;

#[cfg(feature = "parallel")]
#[allow(non_snake_case)]
mod parallel {
    use core::{cell::Cell, ptr::NonNull};

    use crate::qjs;
    pub(crate) use qjs::{JS_HostCall as JS_Call, JS_HostCallConstructor as JS_CallConstructor2};

    /// A call into the engine that ends when this is dropped. It has the flag of the runtime if it
    /// is the outermost one.
    struct HostCall(Option<NonNull<Cell<bool>>>);

    impl HostCall {
        /// # Safety
        /// The lock of the runtime must be held until this is dropped, on this thread.
        unsafe fn begin(rt: *mut qjs::JSRuntime) -> Self {
            Self(NonNull::new(qjs::JS_BeginHostCall(rt).cast()))
        }
    }

    impl Drop for HostCall {
        fn drop(&mut self) {
            if let Some(flag) = self.0 {
                // SAFETY: the flag is part of the runtime, which outlives the call.
                unsafe { flag.as_ref() }.set(false);
            }
        }
    }

    #[inline]
    pub(crate) unsafe fn JS_CallConstructor(
        ctx: *mut qjs::JSContext,
        func_obj: qjs::JSValue,
        argc: qjs::c_int,
        argv: *mut qjs::JSValue,
    ) -> qjs::JSValue {
        // `new` without a `new.target` of its own has the constructor there.
        qjs::JS_HostCallConstructor(ctx, func_obj, func_obj, argc, argv)
    }

    pub(crate) unsafe fn JS_Eval(
        ctx: *mut qjs::JSContext,
        input: *const qjs::c_char,
        input_len: qjs::size_t,
        filename: *const qjs::c_char,
        eval_flags: qjs::c_int,
    ) -> qjs::JSValue {
        let _call = HostCall::begin(qjs::JS_GetRuntime(ctx));
        qjs::JS_Eval(ctx, input, input_len, filename, eval_flags)
    }

    pub(crate) unsafe fn JS_EvalFunction(
        ctx: *mut qjs::JSContext,
        fun_obj: qjs::JSValue,
    ) -> qjs::JSValue {
        let _call = HostCall::begin(qjs::JS_GetRuntime(ctx));
        qjs::JS_EvalFunction(ctx, fun_obj)
    }

    pub(crate) unsafe fn JS_ExecutePendingJob(
        rt: *mut qjs::JSRuntime,
        pctx: *mut *mut qjs::JSContext,
    ) -> qjs::c_int {
        // Hosts ask for the next job until there is none.
        let _call = qjs::JS_IsJobPending(rt).then(|| HostCall::begin(rt));
        qjs::JS_ExecutePendingJob(rt, pctx)
    }
}
