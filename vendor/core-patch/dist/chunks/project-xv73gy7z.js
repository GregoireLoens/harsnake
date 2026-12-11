import {
  Service59,
  node60
} from "./project-s92vvz56.js";
import {
  lazy3
} from "./project-fyp7j01h.js";
import {
  Service83,
  node84,
  settle4,
  canonical3
} from "./project-jxdk6ex4.js";
import {
  Service81
} from "./project-7jpdbd6g.js";

// src/location-services.ts
import {
  Context,
  Deferred,
  Duration,
  Effect,
  Equal,
  Exit,
  Fiber,
  Layer,
  LayerMap,
  MutableHashMap,
  MutableHashSet,
  Option,
  RcMap,
  Scope
} from "effect";
import { Node } from "@opencode/util/effect/app-node";
import { LayerNode } from "@opencode/util/effect/layer-node";
import { withoutParentSpan } from "@opencode/util/observability/tracing";
var HELD_WARNING_AFTER = "30 seconds";
var loadInstance = lazy3(() => import("../instance.js"));
function selector2(locations) {
  return Service59.of({
    provide: (session) => Effect.provide(locations.get(session.location)),
    live: (session) => locations.has(session.location)
  });
}
function buildLocationServiceMap2(replacements = [], childReplacements = []) {
  return Layer.fromBuildMemo((memoMap, owner) => Effect.gen(function* () {
    const globalScope = yield* Scope.fork(owner);
    let closed = false;
    let deferred;
    let buildingFiber;
    yield* Scope.addFinalizer(globalScope, Effect.sync(() => {
      closed = true;
      if (deferred)
        Deferred.doneUnsafe(deferred, Exit.interrupt());
    }));
    const reentrant = () => buildingFiber !== undefined && Fiber.getCurrent() === buildingFiber;
    const reentrantError = () => new Error("A global service booted a Location while its host was still building globals; boot it after startup");
    const host = Effect.suspend(() => {
      if (closed)
        return Effect.interrupt;
      if (deferred) {
        if (reentrant())
          return Effect.die(reentrantError());
        return Deferred.await(deferred);
      }
      const pending = Deferred.makeUnsafe();
      deferred = pending;
      const build = Effect.gen(function* () {
        buildingFiber = Fiber.getCurrent();
        const { globals } = yield* Effect.promise(loadInstance);
        return yield* Layer.buildWithMemoMap(LayerNode.compile(globals(stage1), { replacements: stage1 }), memoMap, globalScope);
      }).pipe(Effect.orDie, Effect.onExit((exit) => Effect.sync(() => {
        buildingFiber = undefined;
        Deferred.doneUnsafe(pending, Exit.map(exit, (context) => ({ tag: Node.tags.values.global, context, replacements })));
      })));
      return build.pipe(withoutParentSpan, Effect.forkIn(globalScope, { startImmediately: true }), Effect.andThen(Deferred.await(pending)));
    });
    const privateBuilds = [];
    const boot = (key, resolved) => {
      if (key.instance)
        return Effect.succeed(privateBuilds[key.instance.owner](key.ref, key.instance.key, resolved));
      return Effect.map(Effect.promise(loadInstance), ({ layer }) => layer(key.ref, { host: resolved, replacements: childReplacements }));
    };
    const builds = MutableHashMap.empty();
    const live = new Set;
    const listeners = new Set;
    const entryScope = (key) => {
      const state = inner.rcMap.state;
      return state._tag === "Open" ? Option.getOrUndefined(MutableHashMap.get(state.map, key))?.scope : undefined;
    };
    const inner = yield* LayerMap.make((key) => {
      for (const listener of listeners)
        listener(key.ref);
      const build = {};
      MutableHashMap.set(builds, key, build);
      const tracked = entryScope(key);
      return Layer.fromBuild((memoMap, scope) => Effect.gen(function* () {
        if (tracked) {
          live.add(tracked);
          yield* Scope.addFinalizer(tracked, Effect.sync(() => live.delete(tracked)));
        }
        const layer = yield* boot(key, yield* host);
        return yield* Layer.buildWithMemoMap(layer, memoMap, scope).pipe(withoutParentSpan);
      }).pipe(Effect.onExit((exit) => {
        const finish = Effect.suspend(() => {
          if (Exit.isSuccess(exit)) {
            return Effect.gen(function* () {
              const lifecycle = Context.get(exit.value, Service81);
              if (Option.getOrUndefined(MutableHashMap.get(builds, key)) !== build)
                return yield* lifecycle.shutdown;
              build.close = lifecycle.shutdown;
            });
          }
          if (Option.getOrUndefined(MutableHashMap.get(builds, key)) !== build)
            return Effect.void;
          MutableHashMap.remove(builds, key);
          return inner.invalidate(key);
        });
        return Exit.isFailure(exit) ? finish.pipe(Effect.forkIn(owner, { startImmediately: true }), Effect.asVoid) : finish;
      })));
    }, { idleTimeToLive: Duration.infinity });
    yield* Effect.addFinalizer(() => Effect.forEach(Array.from(live), (scope) => Effect.exit(Scope.close(scope, Exit.void)), {
      concurrency: "unbounded",
      discard: true
    }));
    const cached = Effect.map(RcMap.keys(inner.rcMap), (keys) => Array.from(keys));
    const at = (ref) => ({ ref: canonical3(ref), instance: undefined });
    const get = (key) => Layer.suspend(() => reentrant() ? Layer.unwrap(Effect.die(reentrantError())) : inner.get(key));
    const contextEffect = (key) => Effect.suspend(() => reentrant() ? Effect.die(reentrantError()) : inner.contextEffect(key));
    const evict = (key) => Effect.suspend(() => {
      const build = Option.getOrUndefined(MutableHashMap.get(builds, key));
      MutableHashMap.remove(builds, key);
      const state = inner.rcMap.state;
      const held = state._tag === "Open" ? Option.getOrUndefined(MutableHashMap.get(state.map, key)) : undefined;
      return inner.invalidate(key).pipe(Effect.andThen(build?.close ?? Effect.void), Effect.andThen(held ? Effect.sleep(HELD_WARNING_AFTER).pipe(Effect.andThen(Effect.suspend(() => Effect.logWarning("location still held after shutdown", {
        directory: key.ref.directory,
        workspaceID: key.ref.workspaceID,
        instance: key.instance?.key,
        holders: held.refCount
      }))), Effect.forkIn(held.scope), Effect.asVoid) : Effect.void));
    });
    const evictAll = (keys) => Effect.forEach(keys, evict, { discard: true, concurrency: "unbounded" }).pipe(Effect.uninterruptible);
    const map = {
      get: (ref) => get(at(ref)),
      contextEffect: (ref) => contextEffect(at(ref)),
      contextEffectOption: (ref) => Effect.suspend(() => reentrant() ? Effect.die(reentrantError()) : inner.contextEffectOption(at(ref))),
      cachedContexts: (ref) => {
        const target = canonical3(ref);
        return Effect.suspend(() => reentrant() ? Effect.die(reentrantError()) : Effect.flatMap(cached, (keys) => Effect.forEach(keys.filter((key) => Equal.equals(key.ref, target)), (key) => inner.contextEffectOption(key).pipe(Effect.catchCause(() => Effect.succeed(Option.none()))), { concurrency: "unbounded" }).pipe(Effect.map((items) => items.flatMap(Option.toArray)))));
      },
      invalidate: (ref) => {
        const target = canonical3(ref);
        return Effect.flatMap(cached, (keys) => evictAll(keys.filter((key) => Equal.equals(key.ref, target))));
      },
      reload: Effect.gen(function* () {
        const keys = yield* cached;
        yield* evictAll(keys);
        yield* settle4(keys.map(contextEffect));
      }),
      keys: Effect.map(cached, (keys) => Array.from(MutableHashSet.fromIterable(keys.map((key) => key.ref)))),
      has: (ref) => {
        const target = canonical3(ref);
        return Effect.map(cached, (keys) => keys.some((key) => Equal.equals(key.ref, target)));
      },
      instances: (build) => Effect.sync(() => {
        const owner = privateBuilds.push(build) - 1;
        const key = (ref, instance) => ({
          ref: canonical3(ref),
          instance: { owner, key: instance }
        });
        return {
          get: (ref, instance) => get(key(ref, instance)),
          has: (ref, instance) => RcMap.has(inner.rcMap, key(ref, instance))
        };
      }),
      onBoot: (listener) => {
        listeners.add(listener);
        return () => {
          listeners.delete(listener);
        };
      }
    };
    const stage1 = [
      node60.replace(Layer.succeed(Service59, selector2(map))),
      ...replacements,
      node84.replace(Layer.succeed(Service83, map))
    ];
    return Context.make(Service83, map);
  }).pipe(Scope.provide(owner)));
}

export { selector2, buildLocationServiceMap2 };
