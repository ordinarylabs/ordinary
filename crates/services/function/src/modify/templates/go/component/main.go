package main

import (
	ordinary "pkg/ordinary"

	witTypes "go.bytecodealliance.org/pkg/wit/types"
)

type Component struct{}

func (c *Component) Setup() witTypes.Result[witTypes.Unit, string] {
	return witTypes.Ok[witTypes.Unit, string](witTypes.Unit{})
}

func (c *Component) Call(_ *ordinary.Ctx, input ordinary.Input, _ witTypes.Option[ordinary.Claims]) witTypes.Result[ordinary.CallRes, string] {
	return witTypes.Ok[ordinary.CallRes, string](
		ordinary.CallRes{ F0: input, F1: 0, F2: ordinary.Metadata{} },
	)
}

func (c *Component) Render(_ *ordinary.Ctx, params ordinary.Output, code ordinary.Code, metadata ordinary.Metadata) witTypes.Result[ordinary.RenderRes, string] {
	metadata = append(metadata, witTypes.Tuple2[string, string]{ F0: "content-type", F1: "text/plain" });

	return witTypes.Ok[ordinary.RenderRes, string](
		ordinary.RenderRes{ F0: []byte(params), F1: 200, F2: metadata },
	)
}

func init() {
	ordinary.RegisterExports(&Component{})
}

func main() {}
