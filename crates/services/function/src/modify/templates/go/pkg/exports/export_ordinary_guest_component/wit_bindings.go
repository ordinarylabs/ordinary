package export_ordinary_guest_component

import (
	guestComponent "pkg/imports/ordinary_guest_component"
	guestTypes "pkg/imports/ordinary_guest_types"
	hostCtx "pkg/imports/ordinary_host_context"

	witTypes "go.bytecodealliance.org/pkg/wit/types"
)

type CallRes = witTypes.Tuple3[guestComponent.Output, guestComponent.Code, guestComponent.Metadata];
type RenderRes = witTypes.Tuple3[guestComponent.Body, guestComponent.Code, guestComponent.Metadata];

var Exports struct {
	Setup func() witTypes.Result[witTypes.Unit, string]
	Call func(_ctx *hostCtx.Ctx, _input guestTypes.Input, _claims witTypes.Option[guestComponent.Claims]) witTypes.Result[CallRes, string]
	Render func(_ctx *hostCtx.Ctx, _params guestTypes.Output, _code guestComponent.Code, _metadata guestComponent.Metadata) witTypes.Result[RenderRes, string]
}

func Setup() witTypes.Result[witTypes.Unit, string] {
	return Exports.Setup()
}

func Call(ctx *hostCtx.Ctx, input guestTypes.Input, claims witTypes.Option[guestComponent.Claims]) witTypes.Result[CallRes, string] {
	return Exports.Call(ctx, input, claims)
}

func Render(ctx *hostCtx.Ctx, params guestTypes.Output, code guestComponent.Code, metadata guestComponent.Metadata) witTypes.Result[RenderRes, string] {
	return Exports.Render(ctx, params, code, metadata)
}
