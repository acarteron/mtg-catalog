using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.IO;
using System.Net.WebSockets;
using System.Threading;
using System.Threading.Tasks;
using Google.Protobuf;
using Mtg.Protocol;

namespace Mtg.Core
{
    public interface ISocket : IDisposable
    {
        Task Connect(Uri uri, string token, CancellationToken stop);
        Task Send(byte[] data, CancellationToken stop);
        /// The next message, or null when the other side has closed.
        Task<byte[]> Receive(CancellationToken stop);
    }

    public sealed class WebSocket : ISocket
    {
        readonly ClientWebSocket socket = new ClientWebSocket();
        readonly byte[] buffer = new byte[16 << 10];

        public Task Connect(Uri uri, string token, CancellationToken stop)
        {
            socket.Options.SetRequestHeader("Authorization", "Bearer " + token);
            socket.Options.KeepAliveInterval = TimeSpan.FromSeconds(15);
            return socket.ConnectAsync(uri, stop);
        }

        public Task Send(byte[] data, CancellationToken stop) =>
            socket.SendAsync(new ArraySegment<byte>(data), WebSocketMessageType.Binary, true, stop);

        public async Task<byte[]> Receive(CancellationToken stop)
        {
            var message = new MemoryStream();
            while (true)
            {
                var r = await socket.ReceiveAsync(new ArraySegment<byte>(buffer), stop).ConfigureAwait(false);
                if (r.MessageType == WebSocketMessageType.Close) return null;
                message.Write(buffer, 0, r.Count);
                if (r.EndOfMessage) return message.ToArray();
            }
        }

        public void Dispose() => socket.Dispose();
    }

    /// The connection of a player to a game. It connects again by itself, asks for what it missed, and
    /// sends again the commands without answer: the server applies each one once. The network runs in the
    /// background; the state changes and the events are raised only in Update, on the thread that calls it.
    public sealed class GameConnection : IDisposable
    {
        readonly Func<ISocket> open;
        readonly Uri uri;
        readonly string token;
        readonly CancellationTokenSource stop = new CancellationTokenSource();
        readonly ConcurrentQueue<Action> inbox = new ConcurrentQueue<Action>();
        readonly List<Command> waiting = new List<Command>();
        readonly SemaphoreSlim sending = new SemaphoreSlim(1);
        ISocket socket;
        // Last event received, which may still be in the inbox. 0 asks for a snapshot.
        ulong received;

        public GameConnection(Func<ISocket> open, Uri uri, string token) => (this.open, this.uri, this.token) = (open, uri, token);

        public TimeSpan RetryAfter { get; set; } = TimeSpan.FromSeconds(2);
        public GameModel Model { get; } = new GameModel();
        public bool Online { get; private set; }
        public ICollection<uint> Connected { get; private set; } = Array.Empty<uint>();
        /// Commands without answer yet.
        public int Waiting { get { lock (waiting) return waiting.Count; } }

        public event Action Loaded;
        public event Action<Event> Happened;
        public event Action<Error> Refused;
        public event Action Changed;

        public void Start() => Task.Run(Run);

        public void Dispose()
        {
            stop.Cancel();
            socket?.Dispose();
        }

        public void Update()
        {
            while (inbox.TryDequeue(out var action)) action();
        }

        public void Send(Command command)
        {
            command.ClientCmdId = Guid.NewGuid().ToString("N");
            lock (waiting) waiting.Add(command);
            var current = socket;
            if (current != null) Task.Run(() => Write(current, new ClientMessage { Command = command }));
        }

        async Task Write(ISocket to, ClientMessage message)
        {
            await sending.WaitAsync(stop.Token).ConfigureAwait(false);
            try { await to.Send(message.ToByteArray(), stop.Token).ConfigureAwait(false); }
            // The reading side fails too, and connects again.
            catch (Exception) { }
            finally { sending.Release(); }
        }

        async Task Run()
        {
            while (!stop.IsCancellationRequested)
            {
                ISocket s = null;
                try
                {
                    s = open();
                    await s.Connect(uri, token, stop.Token).ConfigureAwait(false);
                    await s.Send(new ClientMessage { Hello = new Hello { LastSeq = received } }.ToByteArray(), stop.Token).ConfigureAwait(false);
                    Command[] again;
                    lock (waiting)
                    {
                        again = waiting.ToArray();
                        socket = s;
                    }
                    foreach (var command in again) await Write(s, new ClientMessage { Command = command }).ConfigureAwait(false);
                    Post(() => Online = true);
                    byte[] data;
                    while ((data = await s.Receive(stop.Token).ConfigureAwait(false)) != null) Read(ServerMessage.Parser.ParseFrom(data));
                }
                catch (MissingEventException) { received = 0; }
                catch (Exception) when (!stop.IsCancellationRequested) { }
                catch (Exception) { return; }
                finally
                {
                    lock (waiting) socket = null;
                    s?.Dispose();
                }
                Post(() => Online = false);
                try { await Task.Delay(RetryAfter, stop.Token).ConfigureAwait(false); }
                catch (OperationCanceledException) { return; }
            }
        }

        void Post(Action change) => inbox.Enqueue(() =>
        {
            change();
            Changed?.Invoke();
        });

        void Read(ServerMessage m)
        {
            switch (m.KindCase)
            {
                case ServerMessage.KindOneofCase.Snapshot:
                    received = m.Snapshot.Seq;
                    inbox.Enqueue(() =>
                    {
                        Model.Load(m.Snapshot);
                        Loaded?.Invoke();
                    });
                    break;
                case ServerMessage.KindOneofCase.Event:
                    if (m.Event.Seq <= received) return;
                    if (m.Event.Seq != received + 1) throw new MissingEventException(received, m.Event.Seq);
                    received = m.Event.Seq;
                    inbox.Enqueue(() =>
                    {
                        if (Model.Apply(m.Event)) Happened?.Invoke(m.Event);
                    });
                    break;
                case ServerMessage.KindOneofCase.Ack:
                    Answered(m.Ack.ClientCmdId);
                    break;
                case ServerMessage.KindOneofCase.Error:
                    Answered(m.Error.ClientCmdId);
                    inbox.Enqueue(() => Refused?.Invoke(m.Error));
                    break;
                case ServerMessage.KindOneofCase.Presence:
                    Post(() => Connected = m.Presence.Connected);
                    break;
            }
        }

        void Answered(string id)
        {
            lock (waiting) waiting.RemoveAll(c => c.ClientCmdId == id);
        }
    }
}
