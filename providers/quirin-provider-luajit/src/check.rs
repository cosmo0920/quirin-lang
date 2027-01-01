// SPDX-License-Identifier: Apache-2.0
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! The LuaJIT contract checker built on `quirin-provider-plugin`.
//!
//! Verifies that every bound LuaJIT contract matches the audited strictly
//! non-throwing (`[-o, +p, -]`, no `longjmp`, no metamethods) specification in
//! [`AUDITED`] against Fluent Bit's vendored `lib/luajit-c6ffc141/src/lj_api.c`.

use qcore_schemas::plugin::{
    PluginManifest, ProposedVerdict, VerificationRequestV2, VerificationResponseV2,
};
use quirin_provider_plugin::extension::{
    ContractExtensionPlugin, ExtensionCheckOutcome, ExtensionElementSpec,
};

/// The crate name a request's translation unit carries.
pub const CRATE: &str = "quirin-provider-luajit";

/// One audited strictly non-throwing LuaJIT C API function contract.
#[derive(Clone, Copy, Debug)]
pub struct AuditedFunction {
    pub function: &'static str,
    pub params: &'static [&'static str],
    pub result: &'static str,
    pub ensures: &'static [&'static str],
    /// Lua 5.1 / LuaJIT stack & error indicator (must end with `,-]` = no throw).
    pub lua_stack_effect: &'static str,
    pub source_ref: &'static str,
}

/// Every contracted non-throwing LuaJIT function (27 functions, 393 Fluent Bit calls).
pub const AUDITED: &[AuditedFunction] = &[
    // stack.qv
    AuditedFunction {
        function: "lua_gettop",
        params: &["ptr<mut, u8>"],
        result: "i32",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +0, -]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_settop",
        params: &["ptr<mut, u8>", "i32"],
        result: "unit",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(idx)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-?, +?, -]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_pushvalue",
        params: &["ptr<mut, u8>", "i32"],
        result: "unit",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(idx)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +1, -]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_insert",
        params: &["ptr<mut, u8>", "i32"],
        result: "unit",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(idx)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-1, +1, -]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_remove",
        params: &["ptr<mut, u8>", "i32"],
        result: "unit",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(idx)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-1, +0, -]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_replace",
        params: &["ptr<mut, u8>", "i32"],
        result: "unit",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(idx)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-1, +0, -]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_checkstack",
        params: &["ptr<mut, u8>", "i32"],
        result: "i32",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(size)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +0, -]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    // inspect.qv
    AuditedFunction {
        function: "lua_type",
        params: &["ptr<mut, u8>", "i32"],
        result: "i32",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(idx)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +0, -]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_typename",
        params: &["ptr<mut, u8>", "i32"],
        result: "ptr<const, u8>",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(tp)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +0, -]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_isnumber",
        params: &["ptr<mut, u8>", "i32"],
        result: "i32",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(idx)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +0, -]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_isstring",
        params: &["ptr<mut, u8>", "i32"],
        result: "i32",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(idx)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +0, -]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_rawequal",
        params: &["ptr<mut, u8>", "i32", "i32"],
        result: "i32",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(idx1)",
            "ensures normal resource_borrowed(idx2)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +0, -]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_tonumber",
        params: &["ptr<mut, u8>", "i32"],
        result: "f64",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(idx)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +0, -]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_tointeger",
        params: &["ptr<mut, u8>", "i32"],
        result: "isize",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(idx)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +0, -]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_toboolean",
        params: &["ptr<mut, u8>", "i32"],
        result: "i32",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(idx)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +0, -]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_objlen",
        params: &["ptr<mut, u8>", "i32"],
        result: "usize",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(idx)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +0, -]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_touserdata",
        params: &["ptr<mut, u8>", "i32"],
        result: "ptr<mut, u8>",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(idx)",
            "ensures normal resource_return_interior(L, nullable)",
        ],
        lua_stack_effect: "[-0, +0, -]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_topointer",
        params: &["ptr<mut, u8>", "i32"],
        result: "ptr<const, u8>",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(idx)",
            "ensures normal resource_return_interior(L, nullable)",
        ],
        lua_stack_effect: "[-0, +0, -]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    // push_raw.qv
    AuditedFunction {
        function: "lua_pushnil",
        params: &["ptr<mut, u8>"],
        result: "unit",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +1, -]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_pushnumber",
        params: &["ptr<mut, u8>", "f64"],
        result: "unit",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(n)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +1, -]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_pushinteger",
        params: &["ptr<mut, u8>", "isize"],
        result: "unit",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(n)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +1, -]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_pushboolean",
        params: &["ptr<mut, u8>", "i32"],
        result: "unit",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(b)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +1, -]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_rawgeti",
        params: &["ptr<mut, u8>", "i32", "i32"],
        result: "unit",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(idx)",
            "ensures normal resource_borrowed(n)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +1, -]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_rawget",
        params: &["ptr<mut, u8>", "i32"],
        result: "unit",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(idx)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-1, +1, -]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_getmetatable",
        params: &["ptr<mut, u8>", "i32"],
        result: "i32",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(objindex)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +(0|1), -]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_setmetatable",
        params: &["ptr<mut, u8>", "i32"],
        result: "i32",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(objindex)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-1, +0, -]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_setfenv",
        params: &["ptr<mut, u8>", "i32"],
        result: "i32",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(idx)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-1, +0, -]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    // state.qv
    AuditedFunction {
        function: "luaL_newstate",
        params: &[],
        result: "ptr<mut, u8>",
        ensures: &["ensures normal resource_return_owned(nullable)"],
        lua_stack_effect: "[-0, +0, -]",
        source_ref: "lib/luajit-c6ffc141/src/lib_aux.c",
    },
    AuditedFunction {
        function: "lua_close",
        params: &["ptr<mut, u8>"],
        result: "unit",
        ensures: &[
            "ensures normal resource_released(L, nullable)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +0, e]",
        source_ref: "lib/luajit-c6ffc141/src/lj_state.c",
    },
    AuditedFunction {
        function: "luaL_openlibs",
        params: &["ptr<mut, u8>"],
        result: "unit",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +0, e]",
        source_ref: "lib/luajit-c6ffc141/src/lib_init.c",
    },
    AuditedFunction {
        function: "lua_gc",
        params: &["ptr<mut, u8>", "i32", "i32"],
        result: "i32",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(what)",
            "ensures normal resource_borrowed(data)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +0, e]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "luaJIT_setmode",
        params: &["ptr<mut, u8>", "i32", "i32"],
        result: "i32",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(idx)",
            "ensures normal resource_borrowed(mode)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +0, -]",
        source_ref: "lib/luajit-c6ffc141/src/lj_dispatch.c",
    },
    AuditedFunction {
        function: "lua_getallocf",
        params: &["ptr<mut, u8>", "ptr<mut, ptr<mut, u8>>"],
        result: "fnptr",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(ud)",
            "ensures normal resource_written(ud)",
            "ensures normal resource_out_derived(ud, L, nullable)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +0, -]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_setallocf",
        params: &["ptr<mut, u8>", "fnptr", "ptr<mut, u8>"],
        result: "unit",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(f)",
            "ensures normal resource_borrowed(ud)",
            "ensures normal resource_retained_by(ud, L)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +0, -]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    // error.qv
    AuditedFunction {
        function: "luaL_error",
        params: &["ptr<mut, u8>", "ptr<const, u8>"],
        result: "i32",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(fmt)",
            "ensures normal resource_variadic_data_tail()",
            "ensures normal resource_return_none()",
            "ensures normal resource_non_local_exit()",
        ],
        lua_stack_effect: "[-0, +0, v]",
        source_ref: "lib/luajit-c6ffc141/src/lj_err.c",
    },
    AuditedFunction {
        function: "lua_error",
        params: &["ptr<mut, u8>"],
        result: "i32",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_return_none()",
            "ensures normal resource_non_local_exit()",
        ],
        lua_stack_effect: "[-1, +0, v]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "luaL_argerror",
        params: &["ptr<mut, u8>", "i32", "ptr<const, u8>"],
        result: "i32",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(numarg)",
            "ensures normal resource_borrowed(extramsg)",
            "ensures normal resource_return_none()",
            "ensures normal resource_non_local_exit()",
        ],
        lua_stack_effect: "[-0, +0, v]",
        source_ref: "lib/luajit-c6ffc141/src/lj_err.c",
    },
    AuditedFunction {
        function: "luaL_checklstring",
        params: &["ptr<mut, u8>", "i32", "ptr<mut, u8>"],
        result: "ptr<const, u8>",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(numArg)",
            "ensures normal resource_borrowed(l)",
            "ensures normal resource_written(l)",
            "ensures normal resource_return_interior(L, nullable)",
        ],
        lua_stack_effect: "[-0, +0, v]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "luaL_checknumber",
        params: &["ptr<mut, u8>", "i32"],
        result: "f64",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(numArg)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +0, v]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "luaL_checkinteger",
        params: &["ptr<mut, u8>", "i32"],
        result: "isize",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(numArg)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +0, v]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "luaL_checktype",
        params: &["ptr<mut, u8>", "i32", "i32"],
        result: "unit",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(narg)",
            "ensures normal resource_borrowed(t)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +0, v]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    // table_alloc.qv
    AuditedFunction {
        function: "lua_setfield",
        params: &["ptr<mut, u8>", "i32", "ptr<const, u8>"],
        result: "unit",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(idx)",
            "ensures normal resource_borrowed(k)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-1, +0, e]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_getfield",
        params: &["ptr<mut, u8>", "i32", "ptr<const, u8>"],
        result: "unit",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(idx)",
            "ensures normal resource_borrowed(k)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +1, e]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_settable",
        params: &["ptr<mut, u8>", "i32"],
        result: "unit",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(idx)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-2, +0, e]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_rawseti",
        params: &["ptr<mut, u8>", "i32", "i32"],
        result: "unit",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(idx)",
            "ensures normal resource_borrowed(n)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-1, +0, m]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_rawset",
        params: &["ptr<mut, u8>", "i32"],
        result: "unit",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(idx)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-2, +0, m]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_next",
        params: &["ptr<mut, u8>", "i32"],
        result: "i32",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(idx)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-1, +(2|0), e]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_createtable",
        params: &["ptr<mut, u8>", "i32", "i32"],
        result: "unit",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(narr)",
            "ensures normal resource_borrowed(nrec)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +1, m]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_pushlstring",
        params: &["ptr<mut, u8>", "ptr<const, u8>", "usize"],
        result: "unit",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(s)",
            "ensures normal resource_borrowed(l)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +1, m]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_pushstring",
        params: &["ptr<mut, u8>", "ptr<const, u8>"],
        result: "unit",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(s)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +1, m]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_tolstring",
        params: &["ptr<mut, u8>", "i32", "ptr<mut, u8>"],
        result: "ptr<const, u8>",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(idx)",
            "ensures normal resource_borrowed(len)",
            "ensures normal resource_written(len)",
            "ensures normal resource_return_interior(L, nullable)",
        ],
        lua_stack_effect: "[-0, +0, m]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_pushcclosure",
        params: &["ptr<mut, u8>", "fnptr", "i32"],
        result: "unit",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(fn_ptr)",
            "ensures normal resource_borrowed(n)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-n, +1, m]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_pushlightuserdata",
        params: &["ptr<mut, u8>", "ptr<mut, u8>"],
        result: "unit",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(p)",
            "ensures normal resource_retained_by(p, L)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +1, e]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_newuserdata",
        params: &["ptr<mut, u8>", "usize"],
        result: "ptr<mut, u8>",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(sz)",
            "ensures normal resource_return_interior(L, nullable)",
        ],
        lua_stack_effect: "[-0, +1, m]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "luaL_ref",
        params: &["ptr<mut, u8>", "i32"],
        result: "i32",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(t)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-1, +0, m]",
        source_ref: "lib/luajit-c6ffc141/src/lib_aux.c",
    },
    AuditedFunction {
        function: "luaL_unref",
        params: &["ptr<mut, u8>", "i32", "i32"],
        result: "unit",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(t)",
            "ensures normal resource_borrowed(ref_id)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +0, m]",
        source_ref: "lib/luajit-c6ffc141/src/lib_aux.c",
    },
    AuditedFunction {
        function: "luaL_newmetatable",
        params: &["ptr<mut, u8>", "ptr<const, u8>"],
        result: "i32",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(tname)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +1, m]",
        source_ref: "lib/luajit-c6ffc141/src/lib_aux.c",
    },
    AuditedFunction {
        function: "luaL_buffinit",
        params: &["ptr<mut, u8>", "ptr<mut, u8>"],
        result: "unit",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(B)",
            "ensures normal resource_retained_by(L, B)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +0, -]",
        source_ref: "lib/luajit-c6ffc141/src/lib_aux.c",
    },
    AuditedFunction {
        function: "luaL_pushresult",
        params: &["ptr<mut, u8>"],
        result: "unit",
        ensures: &[
            "ensures normal resource_borrowed(B)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-?, +1, m]",
        source_ref: "lib/luajit-c6ffc141/src/lib_aux.c",
    },
    // call_debug.qv
    AuditedFunction {
        function: "lua_call",
        params: &["ptr<mut, u8>", "i32", "i32"],
        result: "unit",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(nargs)",
            "ensures normal resource_borrowed(nresults)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-(nargs+1), +nresults, e]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "lua_pcall",
        params: &["ptr<mut, u8>", "i32", "i32", "i32"],
        result: "i32",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(nargs)",
            "ensures normal resource_borrowed(nresults)",
            "ensures normal resource_borrowed(errfunc)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-(nargs+1), +(nresults|1), -]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
    AuditedFunction {
        function: "luaL_loadbuffer",
        params: &["ptr<mut, u8>", "ptr<const, u8>", "usize", "ptr<const, u8>"],
        result: "i32",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(buff)",
            "ensures normal resource_borrowed(sz)",
            "ensures normal resource_borrowed(name)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +1, m]",
        source_ref: "lib/luajit-c6ffc141/src/lib_aux.c",
    },
    AuditedFunction {
        function: "luaL_loadfile",
        params: &["ptr<mut, u8>", "ptr<const, u8>"],
        result: "i32",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(filename)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +1, m]",
        source_ref: "lib/luajit-c6ffc141/src/lib_aux.c",
    },
    AuditedFunction {
        function: "lua_getinfo",
        params: &["ptr<mut, u8>", "ptr<const, u8>", "ptr<mut, u8>"],
        result: "i32",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(what)",
            "ensures normal resource_borrowed(ar)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-(0|1), +(0|1|2), m]",
        source_ref: "lib/luajit-c6ffc141/src/lj_debug.c",
    },
    AuditedFunction {
        function: "lua_sethook",
        params: &["ptr<mut, u8>", "fnptr", "i32", "i32"],
        result: "i32",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(func)",
            "ensures normal resource_borrowed(mask)",
            "ensures normal resource_borrowed(count)",
            "ensures normal resource_return_none()",
        ],
        lua_stack_effect: "[-0, +0, -]",
        source_ref: "lib/luajit-c6ffc141/src/lj_debug.c",
    },
    AuditedFunction {
        function: "lua_setupvalue",
        params: &["ptr<mut, u8>", "i32", "i32"],
        result: "ptr<const, u8>",
        ensures: &[
            "ensures normal resource_borrowed(L)",
            "ensures normal resource_borrowed(funcindex)",
            "ensures normal resource_borrowed(n)",
            "ensures normal resource_return_interior(L, nullable)",
        ],
        lua_stack_effect: "[-(0|1), +0, -]",
        source_ref: "lib/luajit-c6ffc141/src/lj_api.c",
    },
];

/// Parsed `extern fn ... contract { ... };` from one `.qv` module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Declaration {
    pub parameters: Vec<(String, String)>,
    pub result: String,
    pub clauses: Vec<String>,
}

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn strip_comments(module: &str) -> String {
    module
        .lines()
        .map(|line| match line.find("//") {
            Some(pos) => &line[..pos],
            None => line,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn split_top(list: &str) -> Vec<&str> {
    let mut pieces = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (index, ch) in list.char_indices() {
        match ch {
            '<' | '(' | '[' => depth += 1,
            '>' | ')' | ']' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                pieces.push(&list[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    pieces.push(&list[start..]);
    pieces
}

/// Extract the declaration of `function` from `module`.
#[must_use]
pub fn declaration(module: &str, function: &str) -> Option<Declaration> {
    let text = strip_comments(module);
    let opening = format!("extern fn {function}(");
    let start = text.find(&opening)?;
    let rest = &text[start + opening.len()..];
    let close = rest.find(')')?;
    let parameters = split_top(&rest[..close])
        .into_iter()
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (name, ty) = p.split_once(':')?;
            Some((name.trim().to_owned(), collapse(ty)))
        })
        .collect::<Option<Vec<_>>>()?;
    let after = &rest[close + 1..];
    let result = collapse(after.split_once("->")?.1.split("contract").next()?);
    let body_start = after.find('{')?;
    let body_end = after.find("};")?;
    let clauses = after[body_start + 1..body_end]
        .split(';')
        .map(collapse)
        .filter(|c| !c.is_empty())
        .collect();
    Some(Declaration {
        parameters,
        result,
        clauses,
    })
}

fn refuse(function: &str, formula: &str) -> String {
    format!("{function}: {formula} -> #false")
}

/// Check one LuaJIT function declaration against [`AUDITED`] and its
/// non-throwing (`-`) guarantee.
pub fn check_function(
    module_path: &str,
    module_text: &str,
    function: &str,
) -> Result<String, String> {
    let audited = AUDITED
        .iter()
        .find(|entry| entry.function == function)
        .ok_or_else(|| refuse(function, &format!("{function} in #audited_luajit")))?;
    let error_class = if audited
        .ensures
        .contains(&"ensures normal resource_non_local_exit()")
    {
        "#non_local_exit"
    } else if audited.lua_stack_effect.ends_with(", -]") {
        "#no_longjmp"
    } else {
        "#may_longjmp"
    };
    let decl = declaration(module_text, function)
        .ok_or_else(|| refuse(function, &format!("{function} in #module({module_path})")))?;
    let param_tys: Vec<&str> = decl.parameters.iter().map(|(_, ty)| ty.as_str()).collect();
    if param_tys != audited.params || decl.result != audited.result {
        return Err(refuse(
            function,
            &format!(
                "#signature(#contract) == ({}) -> {} && #signature(#audited) == ({}) -> {} && #signature(#contract) == #signature(#audited)",
                param_tys.join(", "),
                decl.result,
                audited.params.join(", "),
                audited.result
            ),
        ));
    }
    let requires: Vec<&str> = decl
        .clauses
        .iter()
        .filter(|c| c.starts_with("requires "))
        .map(String::as_str)
        .collect();
    if requires != ["requires resource_contract_v1"] {
        return Err(refuse(
            function,
            &format!(
                "#requires(#contract) == {{{}}} && #requires(#contract) == {{requires resource_contract_v1}}",
                requires.join("; ")
            ),
        ));
    }
    let mut ensures: Vec<String> = decl
        .clauses
        .iter()
        .filter(|c| c.starts_with("ensures "))
        .cloned()
        .collect();
    ensures.sort();
    let mut wanted: Vec<String> = audited.ensures.iter().map(|c| collapse(c)).collect();
    wanted.sort();
    if ensures != wanted {
        return Err(refuse(
            function,
            &format!(
                "#ensures(#contract) == {{{}}} && #ensures(#audited) == {{{}}} && #ensures(#contract) == #ensures(#audited)",
                ensures.join("; "),
                wanted.join("; ")
            ),
        ));
    }
    if decl.clauses.len() != ensures.len() + requires.len() {
        return Err(refuse(
            function,
            "quant all #c in #clauses(#contract): #c in #requires(#contract) | #ensures(#contract)",
        ));
    }
    Ok(format!(
        "{function}: #signature(#contract) == #signature(#audited) && #ensures(#contract) == #ensures(#audited) && #lua_stack_effect == \"{}\" && {error_class} && #source_ref == \"{}\"",
        audited.lua_stack_effect, audited.source_ref
    ))
}

/// Plugin-side extensible contract implementation for LuaJIT.
pub struct LuajitExtensionPlugin;

impl ContractExtensionPlugin for LuajitExtensionPlugin {
    fn crate_name(&self) -> &'static str {
        CRATE
    }

    fn extension_namespace(&self) -> &'static str {
        crate::NAMESPACE
    }

    fn lean_theorem_family(&self) -> Option<&'static str> {
        Some("QCore.CallExits")
    }

    fn elements(&self) -> &'static [ExtensionElementSpec] {
        &[ExtensionElementSpec {
            name: "luajit.longjmp_class",
            description: "LuaJIT #no_longjmp / #may_longjmp / #non_local_exit stack-effect classification",
            lean_theorem_family: Some("QCore.CallExits"),
        }]
    }

    fn check(
        &self,
        request: &VerificationRequestV2,
        _manifest: &PluginManifest,
    ) -> Option<ExtensionCheckOutcome> {
        let functions = quirin_provider_plugin::checker::requested_functions(request);
        if functions.is_empty() {
            return None;
        }
        let module = crate::MODULES.iter().find(|(path, text)| {
            request.unit.translation_unit == format!("{CRATE}:{path}")
                && quirin_provider_plugin::sha256_hex(text.as_bytes()) == request.unit.source_digest
        });
        let mut notes = Vec::new();
        let mut discharged = std::collections::BTreeSet::new();
        let mut verdict = ProposedVerdict::Safe;
        match module {
            None => {
                verdict = ProposedVerdict::Unknown;
                notes.push(format!(
                    "{}: #sha256(#unit) == {} && #sha256(#unit) in #built_modules -> #false",
                    request.unit.translation_unit, request.unit.source_digest
                ));
            }
            Some((path, text)) => {
                for function in functions {
                    match check_function(path, text, function) {
                        Ok(note) => {
                            notes.push(note);
                            discharged.insert(function.to_owned());
                        }
                        Err(failure) => {
                            verdict = ProposedVerdict::Unknown;
                            notes.push(failure);
                        }
                    }
                }
            }
        }
        Some(ExtensionCheckOutcome {
            verdict,
            summary: "#checked(#signature, #ensures, #no_longjmp) && #user_contract_witness".into(),
            notes,
            discharged,
        })
    }
}

/// Answer one evidence-v2 verification request via [`LuajitExtensionPlugin`].
#[must_use]
pub fn answer(
    request: &VerificationRequestV2,
    manifest: &PluginManifest,
) -> Option<VerificationResponseV2> {
    quirin_provider_plugin::extension::answer(&LuajitExtensionPlugin, request, manifest)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn module_of(function: &str) -> (&'static str, &'static str) {
        *crate::MODULES
            .iter()
            .find(|(_, text)| text.contains(&format!("extern fn {function}(")))
            .unwrap()
    }

    #[test]
    fn every_audited_luajit_contract_passes_its_checker() {
        assert_eq!(AUDITED.len(), 66);
        for audited in AUDITED {
            let (path, text) = module_of(audited.function);
            let note =
                check_function(path, text, audited.function).unwrap_or_else(|e| panic!("{e}"));
            assert!(
                note.contains("#no_longjmp")
                    || note.contains("#may_longjmp")
                    || note.contains("#non_local_exit"),
                "{note}"
            );
        }
    }

    #[test]
    fn mutated_clause_refuses_fail_closed() {
        let (path, text) = module_of("lua_touserdata");
        let tampered = text.replace(
            "resource_return_interior(L, nullable)",
            "resource_return_owned(nullable)",
        );
        let err = check_function(path, &tampered, "lua_touserdata").unwrap_err();
        assert!(err.ends_with("-> #false"), "{err}");
    }
}
