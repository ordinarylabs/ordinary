package function

import (
	"pkg/exports/export_ordinary_guest_component"
	guestComponent "pkg/imports/ordinary_guest_component"
	guestTypes "pkg/imports/ordinary_guest_types"
	hostCtx "pkg/imports/ordinary_host_context"

	_ "pkg/exports/wit_exports"

	witTypes "go.bytecodealliance.org/pkg/wit/types"
)

type CallRes = export_ordinary_guest_component.CallRes
type RenderRes = export_ordinary_guest_component.RenderRes
type Ctx = hostCtx.Ctx
type Input = guestTypes.Input
type Output = guestTypes.Output
type Code = guestComponent.Code
type Claims = guestComponent.Claims
type Metadata = guestComponent.Metadata

type Component interface {
	Setup() witTypes.Result[witTypes.Unit, string]
	Call(_ctx *hostCtx.Ctx, _input Input, _claims witTypes.Option[Claims]) witTypes.Result[CallRes, string]
	Render(_ctx *hostCtx.Ctx, _params Output, _code uint16, _metadata guestComponent.Metadata) witTypes.Result[export_ordinary_guest_component.RenderRes, string]
}

func RegisterExports(c Component) {
	export_ordinary_guest_component.Exports.Setup = func() witTypes.Result[witTypes.Unit, string] {
		return c.Setup()
	}
	export_ordinary_guest_component.Exports.Call = func(ctx *hostCtx.Ctx, input Input, claims witTypes.Option[Claims]) witTypes.Result[CallRes, string] {
		return c.Call(ctx, input, claims)
	}
	export_ordinary_guest_component.Exports.Render = func(ctx *hostCtx.Ctx, params Output, code Code, metadata guestComponent.Metadata) witTypes.Result[export_ordinary_guest_component.RenderRes, string] {
		return c.Render(ctx, params, code, metadata)
	}
}
