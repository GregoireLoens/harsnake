import { Layer } from "effect";
import { LayerNode } from "@opencode/util/effect/layer-node";
import { Instance } from "./instance/service.js";
import { LocationServiceMap } from "./location-service-map.js";
export { LocationServiceMap } from "./location-service-map.js";
export type LocationServices = Instance.Services;
/** The default selector: every Session shares its Location's default instance. */
export declare function selector(locations: LocationServiceMap.Interface): Instance.Interface;
export declare function buildLocationServiceMap(replacements?: LayerNode.Replacements, childReplacements?: LayerNode.Replacements): Layer.Layer<LocationServiceMap.Service>;
